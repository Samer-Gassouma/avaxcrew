use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use mercury::{
    api, config::Config, orchestrator::avax_to_wei, relayer::Relayer, types::WalletRole,
};
use serde_json::{Value, json};
use std::sync::OnceLock;
use tokio::time::{Duration, sleep, timeout};
use tower::ServiceExt;
fn app() -> Router {
    let mut config = Config::load();
    config.force_simulated = true;
    config.llm_provider = "deterministic".into();
    config.bid_delay_ms = 2;
    api::router(Relayer(config))
}
async fn call(app: &Router, path: &str, body: Option<Value>) -> Value {
    let (request, status) = match body {
        Some(v) => (
            Request::post(path)
                .header("content-type", "application/json")
                .body(Body::from(v.to_string())),
            202,
        ),
        None => (Request::get(path).body(Body::empty()), 200),
    };
    let response = app.clone().oneshot(request.unwrap()).await.unwrap();
    assert_eq!(response.status(), status);
    serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap()
}
/// Send an arbitrary request and return `(status, parsed JSON body)`.
async fn send(app: &Router, request: Request<Body>) -> (u16, Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), 8_000_000).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}
/// Mode A verification runs real `forge test` inside a temp Foundry project
/// keyed only by task id and attempt (`mercury-verify-<task>-<attempt>`), and
/// task ids restart at 1 for every mission. Parallel Mode A missions would
/// therefore clobber each other's workspaces; this lock serializes every test
/// that drives a forge-backed mission.
static FORGE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
async fn lock_forge() -> tokio::sync::MutexGuard<'static, ()> {
    FORGE_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}
/// Poll `GET /api/missions/{id}` until the mission leaves the running states.
async fn wait_until_done(app: &Router, id: &str) -> Value {
    timeout(Duration::from_secs(300), async {
        loop {
            let mission = call(app, &format!("/api/missions/{id}"), None).await;
            let status = mission["status"].as_str().unwrap_or_default();
            if status != "running" && status != "created" {
                return mission;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("mission did not reach a terminal state within the timeout")
}
fn event_types(mission: &Value) -> Vec<String> {
    mission["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap_or_default().to_string())
        .collect()
}
fn assert_event_count(types: &[String], expected: &str, count: usize) {
    let actual = types.iter().filter(|t| t.as_str() == expected).count();
    assert_eq!(actual, count, "expected {count} {expected} event(s)");
}
fn assert_events_present(types: &[String], expected: &[&str]) {
    for event in expected {
        assert!(
            types.iter().any(|t| t == event),
            "missing {event} event in the mission stream"
        );
    }
}
/// Every event belongs to the mission and carries strictly increasing seq.
fn assert_event_stream_invariants(mission: &Value, id: &str) {
    let events = mission["events"].as_array().unwrap();
    assert!(!events.is_empty(), "mission stream must not be empty");
    let mut last_seq = 0;
    for event in events {
        assert_eq!(event["missionId"], id, "every event belongs to the mission");
        let seq = event["seq"].as_u64().unwrap();
        assert!(seq > last_seq, "seq must be strictly increasing");
        last_seq = seq;
        assert!(
            event["timestamp"].as_str().unwrap().ends_with('Z'),
            "timestamps are RFC3339 UTC"
        );
    }
}
#[tokio::test]
async fn health() {
    assert_eq!(call(&app(), "/health", None).await["ok"], true)
}
#[tokio::test]
async fn agents() {
    assert_eq!(
        call(&app(), "/api/agents", None).await["agents"]
            .as_array()
            .unwrap()
            .len(),
        3
    )
}
#[tokio::test]
async fn agents_expose_reputation() {
    let response = call(&app(), "/api/agents", None).await;
    let agents = response["agents"].as_array().unwrap();
    let mut scores = vec![];
    for agent in agents {
        assert_eq!(agent["active"], true);
        let score = agent["reputationScore"].as_u64().unwrap();
        assert!(
            score <= 1000,
            "reputationScore within 0..=1000, got {score}"
        );
        scores.push(score);
    }
    let mut sorted = scores.clone();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(scores, sorted, "agents sorted by reputation desc");
}
#[tokio::test]
async fn settlement_and_ledger() {
    let app = app();
    let response = call(
        &app,
        "/api/missions",
        Some(json!({"mode":"mission","prompt":"Build a vault","budgetAvax":"0.1"})),
    )
    .await;
    let id = response["missionId"].as_str().unwrap();
    let mission = timeout(Duration::from_secs(2), async {
        loop {
            let m = call(&app, &format!("/api/missions/{id}"), None).await;
            if m["status"] == "settled" {
                break m;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(mission["deliverables"].as_array().unwrap().len(), 2);
    let ledger = call(&app, "/api/ledger", None).await;
    assert_eq!(
        ledger["ledger"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["step"] == "task.settled")
            .count(),
        2
    );
    assert!(
        mission["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["verifications"][0]["passed"] == true)
    );
    assert_eq!(ledger["ledger"][0]["missionId"], id);
}

#[tokio::test]
async fn deferred_audit_runs_once() {
    let _forge = lock_forge().await;
    let app = app();
    let created = call(&app,"/api/missions",Some(json!({"mode":"audit","prompt":"Audit and repair","targetId":"access-control-vault","budget":"1","autoRun":false}))).await;
    let id = created["missionId"].as_str().unwrap();
    let path = format!("/api/missions/{id}");
    assert_eq!(call(&app, &path, None).await["status"], "created");
    for _ in 0..2 {
        assert_eq!(
            call(&app, &format!("{path}/run"), Some(json!({}))).await["missionId"],
            id
        );
    }
    let m = timeout(Duration::from_secs(90), async {
        loop {
            let m = call(&app, &path, None).await;
            if m["status"] != "running" {
                break m;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        m["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "mission.completed")
            .count(),
        1
    );
    if mercury::verifier::forge_available() {
        assert_eq!(m["status"], "settled");
        assert_eq!(m["tasks"].as_array().unwrap().len(), 2);
        for task in m["tasks"].as_array().unwrap() {
            assert_eq!(task["verifications"][0]["passed"], true);
        }
    }
}

// ---------------------------------------------------------------------------
// /health
// ---------------------------------------------------------------------------

#[tokio::test]
async fn health_reports_service_and_chain_state() {
    let app = app();
    let mut config = Config::load();
    config.force_simulated = true;
    for path in ["/health", "/api/health"] {
        let body = call(&app, path, None).await;
        assert_eq!(body["ok"], true, "{path} reports healthy");
        assert_eq!(body["chain_id"], config.chain_id, "{path} chain id");
        assert_eq!(body["rpc_mode"], "sim", "{path} forced simulation");
        assert!(
            body["contracts_configured"].is_boolean(),
            "{path} contracts flag"
        );
        assert!(body["uptime_secs"].is_u64(), "{path} uptime");
        assert!(
            body["forgeAvailable"].is_boolean(),
            "{path} forge availability flag"
        );
        // Forced simulation never touches the RPC, so no block is reported.
        assert!(body["blockNumber"].is_null(), "{path} block number");
    }
}

// ---------------------------------------------------------------------------
// /api/agents
// ---------------------------------------------------------------------------

#[tokio::test]
async fn agents_endpoint_lists_the_three_specialists() {
    let app = app();
    let config = Config::load();
    let body = call(&app, "/api/agents", None).await;
    let agents = body["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 3, "researcher, developer and verifier");
    let mut roles: Vec<&str> = agents.iter().map(|a| a["role"].as_str().unwrap()).collect();
    roles.sort_unstable();
    assert_eq!(roles, ["developer", "researcher", "verifier"]);
    let mut scores = vec![];
    for agent in agents {
        let address = agent["address"].as_str().unwrap();
        assert!(
            address.starts_with("0x") && address.len() == 42,
            "{address}"
        );
        assert_eq!(agent["active"], true);
        assert_eq!(
            agent["snowtraceUrl"],
            format!("https://testnet.snowtrace.io/address/{address}")
        );
        let score = agent["reputationScore"].as_u64().unwrap();
        assert!(
            score <= 1000,
            "reputationScore within 0..=1000, got {score}"
        );
        scores.push(score);
        let role = match agent["role"].as_str().unwrap() {
            "researcher" => WalletRole::Researcher,
            "developer" => WalletRole::Developer,
            "verifier" => WalletRole::Verifier,
            other => panic!("unexpected agent role {other}"),
        };
        assert_eq!(
            address,
            config.role_address(role).to_string(),
            "agent wallet matches the configured {role} address"
        );
        for field in [
            "name",
            "capabilities",
            "endpoint",
            "stakeAvax",
            "basePriceAvax",
            "completedJobs",
            "failedJobs",
            "totalEarnedAvax",
            "balanceAvax",
        ] {
            assert!(!agent[field].is_null(), "agent field {field} present");
        }
    }
    let mut sorted = scores.clone();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(scores, sorted, "agents sorted by reputation desc");
}

// ---------------------------------------------------------------------------
// Mode A: Smart-Contract Invariant Verification & Auto-Remediation
// ---------------------------------------------------------------------------

/// What each Mode A preset must produce: the deterministic auditor bank entry
/// for the target plus the documented benchmark invariant.
struct ModeAExpectation {
    target_id: &'static str,
    contract_name: &'static str,
    finding_title: &'static str,
    severity: &'static str,
    invariant: &'static str,
}

const ACCESS_CONTROL_VAULT: ModeAExpectation = ModeAExpectation {
    target_id: "access-control-vault",
    contract_name: "AccessControlVault",
    finding_title: "Missing access control on treasury management",
    severity: "high",
    invariant: "Only the owner can change the treasury or move funds",
};

const ACCOUNTING_POOL: ModeAExpectation = ModeAExpectation {
    target_id: "accounting-pool",
    contract_name: "AccountingPool",
    finding_title: "Withdrawal bonus is paid but never debited",
    severity: "critical",
    invariant: "The pool balance always covers recorded balances; no depositor withdraws more than entitled",
};

const TREASURY_VAULT: ModeAExpectation = ModeAExpectation {
    target_id: "treasury-vault",
    contract_name: "TreasuryVault",
    finding_title: "Missing owner check on withdraw",
    severity: "high",
    invariant: "Only the owner can move funds out of the vault",
};

/// Drive a full Mode A mission over HTTP for one preset target and assert the
/// whole audit → proof → patch → re-verify → settle lifecycle.
async fn run_mode_a(target: ModeAExpectation) -> Value {
    let _forge = lock_forge().await;
    let app = app();
    let created = call(
        &app,
        "/api/missions",
        Some(json!({
            "mode": "audit",
            "prompt": "Audit the benchmark contract, prove the finding on the EVM and remediate it",
            "targetId": target.target_id,
            "budgetAvax": "1",
        })),
    )
    .await;
    let id = created["missionId"]
        .as_str()
        .expect("missionId")
        .to_string();
    assert_eq!(created["wsUrl"], "/ws");

    let mission = wait_until_done(&app, &id).await;
    assert_eq!(mission["id"], id);
    assert_eq!(mission["mode"], "audit");
    assert_eq!(mission["targetId"], target.target_id);
    assert_eq!(mission["simulated"], true, "forced simulation ledger");

    assert_event_stream_invariants(&mission, &id);
    let types = event_types(&mission);
    assert_events_present(
        &types,
        &[
            "mission.created",
            "mission.planned",
            "agent.discovered",
            "task.created",
            "proposal.submitted",
            "proposal.accepted",
            "task.started",
            "deliverable.submitted",
            "verification.output",
            "verification.completed",
            "task.settled",
            "reputation.updated",
            "budget.refunded",
            "mission.completed",
        ],
    );
    assert_event_count(&types, "task.created", 2);
    assert_event_count(&types, "finding.reported", 1);
    assert_event_count(&types, "remediation.proposed", 1);
    assert_event_count(&types, "task.settled", 2);
    assert_event_count(&types, "task.retry", 0);

    // The remediation event carries the patch and points at the audit finding.
    let remediation = mission["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "remediation.proposed")
        .expect("remediation event");
    assert_eq!(remediation["data"]["findingId"], "f_01");
    assert_eq!(remediation["data"]["taskId"], 2);
    let diff = remediation["data"]["diff"].as_str().unwrap();
    assert!(
        diff.contains(target.contract_name),
        "diff references the target contract: {diff}"
    );
    let patched = remediation["data"]["patchedSource"].as_str().unwrap();
    assert!(
        patched.contains(&format!("contract {}", target.contract_name)),
        "patched source keeps the target contract"
    );

    let tasks = mission["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0]["kind"], "audit");
    assert_eq!(tasks[1]["kind"], "remediate");
    assert_eq!(tasks[0]["taskId"], 1);
    assert_eq!(tasks[1]["taskId"], 2);
    // The auditor proves the finding with a Foundry invariant test; the
    // patcher ships a minimal Solidity patch.
    assert_eq!(tasks[0]["deliverables"][0]["kind"], "test");
    assert_eq!(tasks[0]["deliverables"][0]["language"], "solidity");
    assert_eq!(tasks[1]["deliverables"][0]["kind"], "patch");
    assert_eq!(tasks[1]["deliverables"][0]["language"], "solidity");
    // Competing bids, exactly one accepted per task.
    for task in tasks {
        let proposals = task["proposals"].as_array().unwrap();
        assert!(
            !proposals.is_empty(),
            "task {} got proposals",
            task["taskId"]
        );
        assert_eq!(
            proposals.iter().filter(|p| p["accepted"] == true).count(),
            1,
            "task {} has exactly one accepted proposal",
            task["taskId"]
        );
    }

    // The deterministic auditor reports the documented benchmark finding.
    let findings = mission["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    let finding = &findings[0];
    assert_eq!(finding["id"], "f_01");
    assert_eq!(finding["title"], target.finding_title);
    assert_eq!(finding["severity"], target.severity);
    assert_eq!(finding["invariant"], target.invariant);

    // Escrow accounting always balances: spent + refunded == budget.
    let budget = avax_to_wei("1").unwrap();
    let result = &mission["result"];
    let spent = avax_to_wei(result["spentAvax"].as_str().unwrap()).unwrap();
    let refunded = avax_to_wei(result["refundedAvax"].as_str().unwrap()).unwrap();
    assert_eq!(spent + refunded, budget, "escrowed budget fully accounted");

    if mercury::verifier::forge_available() {
        assert_eq!(mission["status"], "settled");
        assert_eq!(mission["phase"], "refunded");
        assert!(mission["error"].is_null(), "no mission error on success");
        assert_eq!(finding["proven"], true, "invariant proven on the EVM");
        assert_eq!(
            finding["remediated"], true,
            "patch accepted by the verifier"
        );
        assert_eq!(spent > 0, true, "specialists were paid for settled work");
        for task in tasks {
            assert_eq!(task["status"], "Completed");
            assert_eq!(task["retryCount"], 0);
            let verifications = task["verifications"].as_array().unwrap();
            assert_eq!(verifications.len(), 1);
            let report = &verifications[0];
            assert_eq!(report["passed"], true);
            assert_eq!(report["kind"], "forge");
            assert_eq!(report["taskId"], task["taskId"]);
            assert_eq!(report["attempt"], 1);
            assert!(
                report["verificationHash"]
                    .as_str()
                    .unwrap()
                    .starts_with("0x"),
                "verification hash is keccak256"
            );
            let checks = report["checks"].as_array().unwrap();
            assert!(!checks.is_empty());
            assert!(
                checks.iter().all(|c| c["passed"] == true),
                "all verification checks pass: {checks:?}"
            );
        }
        // The remediation report must show both halves of the proof: the
        // invariant still fails on the original and holds on the patched
        // contract, with no functional regressions.
        let check_names: Vec<&str> = tasks[1]["verifications"][0]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        for expected in [
            "invariant_fails_on_original",
            "invariant_holds_on_patched",
            "functional_tests_pass_on_patched",
        ] {
            assert!(
                check_names.contains(&expected),
                "remediation report missing check {expected}: {check_names:?}"
            );
        }
    } else {
        // Degraded mode: without a local EVM runner nothing can be proven, so
        // both tasks fail verification and the full budget is refunded.
        assert_eq!(mission["status"], "error");
        assert_eq!(mission["phase"], "error");
        assert!(mission["error"].as_str().unwrap().contains("failed"));
        assert_eq!(finding["proven"], false);
        assert_eq!(finding["remediated"], false);
        assert_eq!(spent, 0);
        assert_eq!(refunded, budget);
        assert_event_count(&types, "mission.error", 1);
    }

    // The aggregated ledger exposes every simulated step of this mission.
    let ledger = call(&app, "/api/ledger", None).await;
    let entries = ledger["ledger"].as_array().unwrap();
    assert!(!entries.is_empty());
    assert!(
        entries.iter().all(|e| e["missionId"] == id),
        "ledger scoped to the mission"
    );
    assert!(
        entries.iter().all(|e| e["simulated"] == true),
        "simulated ledger entries flagged"
    );
    assert_eq!(
        entries
            .iter()
            .filter(|e| e["step"] == "task.settled")
            .count(),
        2,
        "one settlement entry per task"
    );
    assert!(
        entries.iter().any(|e| e["step"] == "budget.refunded"),
        "refund recorded in the ledger"
    );
    mission
}

#[tokio::test]
async fn mode_a_access_control_vault_verification() {
    run_mode_a(ACCESS_CONTROL_VAULT).await;
}

#[tokio::test]
async fn mode_a_accounting_pool_verification() {
    run_mode_a(ACCOUNTING_POOL).await;
}

#[tokio::test]
async fn mode_a_treasury_vault_verification() {
    run_mode_a(TREASURY_VAULT).await;
}

// ---------------------------------------------------------------------------
// Mode B: general autonomous mission lifecycle
// ---------------------------------------------------------------------------

#[tokio::test]
async fn mode_b_mission_lifecycle() {
    let app = app();
    // Deferred creation makes the pre-run state deterministic.
    let created = call(
        &app,
        "/api/missions",
        Some(json!({
            "mode": "mission",
            "title": "Launch the Mercury landing page",
            "prompt": "Research three competitors for an AI startup landing page, build the page, and verify it works.",
            "budgetAvax": "1",
            "autoRun": false,
        })),
    )
    .await;
    let id = created["missionId"]
        .as_str()
        .expect("missionId")
        .to_string();
    assert_eq!(created["wsUrl"], "/ws");

    // Before the run: created, no tasks, no events, listed in the collection.
    let pending = call(&app, &format!("/api/missions/{id}"), None).await;
    assert_eq!(pending["status"], "created");
    assert_eq!(pending["mode"], "mission");
    assert_eq!(pending["title"], "Launch the Mercury landing page");
    assert_eq!(pending["tasks"].as_array().unwrap().len(), 0);
    assert_eq!(pending["events"].as_array().unwrap().len(), 0);
    let listed = call(&app, "/api/missions", None).await;
    let missions = listed["missions"].as_array().unwrap();
    assert_eq!(missions.len(), 1);
    assert_eq!(missions[0]["id"], id);

    // Start the run; a second start while pending/running is a no-op 202.
    let started = call(&app, &format!("/api/missions/{id}/run"), Some(json!({}))).await;
    assert_eq!(started["missionId"], id);
    let restarted = call(&app, &format!("/api/missions/{id}/run"), Some(json!({}))).await;
    assert_eq!(restarted["missionId"], id);

    let mission = wait_until_done(&app, &id).await;
    assert_eq!(mission["id"], id);
    assert_eq!(mission["mode"], "mission");
    assert_eq!(mission["status"], "settled");
    assert_eq!(mission["phase"], "refunded");
    assert_eq!(mission["simulated"], true);
    assert!(mission["error"].is_null());
    assert_eq!(mission["findings"].as_array().unwrap().len(), 0);

    // Research -> Develop, both settled with passing structural checks.
    let tasks = mission["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0]["kind"], "research");
    assert_eq!(tasks[1]["kind"], "develop");
    assert_eq!(tasks[0]["deliverables"][0]["kind"], "report");
    assert_eq!(tasks[1]["deliverables"][0]["kind"], "artifact");
    assert_eq!(tasks[1]["deliverables"][0]["language"], "html");
    for task in tasks {
        assert_eq!(task["status"], "Completed");
        assert_eq!(task["retryCount"], 0);
        let proposals = task["proposals"].as_array().unwrap();
        assert!(!proposals.is_empty());
        assert_eq!(
            proposals.iter().filter(|p| p["accepted"] == true).count(),
            1
        );
        let verifications = task["verifications"].as_array().unwrap();
        assert_eq!(verifications.len(), 1);
        assert_eq!(verifications[0]["passed"], true);
        assert_eq!(verifications[0]["kind"], "checks");
        assert!(
            verifications[0]["checks"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["passed"] == true)
        );
    }

    // Full event lifecycle, strictly ordered, no retries or errors.
    assert_event_stream_invariants(&mission, &id);
    let types = event_types(&mission);
    assert_events_present(
        &types,
        &[
            "mission.created",
            "mission.planned",
            "agent.discovered",
            "task.created",
            "proposal.submitted",
            "proposal.accepted",
            "task.started",
            "deliverable.submitted",
            "verification.output",
            "verification.completed",
            "task.settled",
            "reputation.updated",
            "budget.refunded",
            "mission.completed",
        ],
    );
    assert_event_count(&types, "task.created", 2);
    assert_event_count(&types, "proposal.accepted", 2);
    assert_event_count(&types, "deliverable.submitted", 2);
    assert_event_count(&types, "verification.completed", 2);
    assert_event_count(&types, "task.settled", 2);
    assert_event_count(&types, "task.retry", 0);
    assert_event_count(&types, "mission.error", 0);
    assert_event_count(&types, "finding.reported", 0);

    // Budget accounting: specialists were paid and the rest refunded.
    let budget = avax_to_wei("1").unwrap();
    let result = &mission["result"];
    let spent = avax_to_wei(result["spentAvax"].as_str().unwrap()).unwrap();
    let refunded = avax_to_wei(result["refundedAvax"].as_str().unwrap()).unwrap();
    assert_eq!(spent + refunded, budget);
    assert!(spent > 0, "settled tasks pay the specialists");
    assert!(
        result["summary"]
            .as_str()
            .unwrap()
            .contains("Mission completed")
    );

    // Mission ledger and the aggregated ledger endpoint agree.
    let ledger = call(&app, "/api/ledger", None).await;
    let entries = ledger["ledger"].as_array().unwrap();
    let mine: Vec<&Value> = entries.iter().filter(|e| e["missionId"] == id).collect();
    assert!(!mine.is_empty());
    assert!(mine.iter().all(|e| e["simulated"] == true));
    assert!(
        mine.iter()
            .any(|e| e["step"] == "budget.refunded" && e["missionId"] == id),
        "refund recorded in the ledger"
    );
    assert_eq!(
        mission["ledger"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["step"] == "task.settled")
            .count(),
        2
    );
}

#[tokio::test]
async fn unknown_mission_returns_not_found() {
    let app = app();
    let (status, body) = send(
        &app,
        Request::get("/api/missions/m_404")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "not_found");
    let (status, body) = send(
        &app,
        Request::post("/api/missions/m_404/run")
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(status, 404);
    assert_eq!(body["error"]["code"], "not_found");
}
