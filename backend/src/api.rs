use crate::{
    events::EventBus,
    relayer::Relayer,
    store::{Store, plan_tasks},
    types::*,
    util::*,
};
use alloy::primitives::U256;
use axum::{
    Json, Router,
    extract::{Path, State, WebSocketUpgrade, ws::Message},
    http::{HeaderValue, Method, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::config::{Config, FUJI_CHAIN_ID};
use alloy::{
    primitives::Address,
    providers::{Provider, ProviderBuilder},
    rpc::types::TransactionRequest,
    signers::local::PrivateKeySigner,
};

fn live(c: &Config) -> bool {
    !c.force_simulated && std::env::var("MERCURY_LIVE_PAYMENTS").as_deref() == Ok("1")
}

/// Browser origins allowed to call the API:
/// - https://mercury-avax*.vercel.app (Vercel deployments of the frontend)
/// - https://*.vercel.app (any other Vercel preview/deployment)
/// - http://localhost:3000 (local frontend dev server)
///
/// `https://*.vercel.app` already covers `https://mercury-avax*.vercel.app`;
/// only https origins on a vercel.app subdomain are accepted (the apex is not
/// a frontend origin), and everything else is rejected.
fn cors_allows(origin: &HeaderValue, _parts: &axum::http::request::Parts) -> bool {
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    if origin == "http://localhost:3000" {
        return true;
    }
    origin
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .is_some_and(|host| host.ends_with(".vercel.app"))
}

async fn transfer(c: &Config, to: Address, amount: &str) -> Option<(String, Option<u64>)> {
    let signer = c
        .buyer_private_key
        .as_ref()?
        .parse::<PrivateKeySigner>()
        .ok()?;
    if signer.address() != c.buyer_address || c.chain_id != FUJI_CHAIN_ID || to == Address::ZERO {
        return None;
    }
    let provider = ProviderBuilder::new()
        .wallet(signer)
        .connect_http(c.fuji_rpc_url.parse().ok()?);
    if provider.get_chain_id().await.ok()? != FUJI_CHAIN_ID {
        return None;
    }
    let mut tx = TransactionRequest::default()
        .to(to)
        .value(parse_avax(amount).ok()?);
    tx.chain_id = Some(FUJI_CHAIN_ID);
    let receipt = provider
        .send_transaction(tx)
        .await
        .ok()?
        .get_receipt()
        .await
        .ok()?;
    receipt
        .status()
        .then(|| (receipt.transaction_hash.to_string(), receipt.block_number))
}

struct App {
    payments: tokio::sync::Mutex<()>,
    relay: Relayer,
    store: Store,
    bus: Arc<EventBus>,
    started: Instant,
}
type Shared = Arc<App>;
impl App {
    fn new(relay: Relayer) -> Shared {
        let bus = Arc::new(EventBus::default());
        Arc::new(Self {
            payments: Default::default(),
            relay,
            store: Store::new(bus.clone()),
            bus,
            started: Instant::now(),
        })
    }
    fn create(&self, r: CreateMissionRequest) -> Result<String, String> {
        let budget = parse_avax(&r.budget_avax)?;
        let plan = plan_tasks(r.mode);
        let count = U256::from(plan.len());
        if r.prompt.trim().is_empty() || budget < count {
            return Err("Provide a prompt and at least one wei per task".into());
        }
        let id = self.store.next_mission_id();
        let tasks = plan
            .into_iter()
            .enumerate()
            .map(|(i, (kind, title))| {
                let price = budget / count + if i == 0 { budget % count } else { U256::ZERO };
                TaskInfo {
                    task_id: i as u64 + 1,
                    mission_id: id[2..].parse().unwrap(),
                    title,
                    kind,
                    status: TaskStatus::Open,
                    verifier: self.relay.0.verifier_address.to_string(),
                    specialist: None,
                    price_avax: None,
                    max_budget_avax: format_avax(price),
                    max_retries: r.max_retries.unwrap_or(0),
                    retry_count: 0,
                    proposals: vec![],
                    deliverables: vec![],
                    verifications: vec![],
                }
            })
            .collect();
        self.store.insert(Mission {
            id: id.clone(),
            mode: r.mode,
            title: r
                .title
                .unwrap_or_else(|| r.prompt.chars().take(80).collect()),
            prompt: r.prompt,
            budget_avax: format_avax(budget),
            target_id: r.target_id,
            phase: MissionPhase::Created,
            tasks,
            events: vec![],
            ledger: vec![],
            findings: vec![],
            result: None,
            error: None,
            onchain_mission_id: None,
            created_at: now_iso(),
            updated_at: now_iso(),
        });
        Ok(id)
    }
    async fn execute(&self, id: &str) -> Mission {
        let s = &self.store;
        let c = &self.relay.0;
        let m = s.get(id).unwrap();
        let emit = |name: &str, actor: &str, msg: &str, data: Value, task| {
            s.emit(id, name, actor, msg.into(), data, task, None, None)
        };
        emit(
            "mission.created",
            "buyer",
            &m.title,
            json!({"mode":m.mode,"title":m.title,"budgetAvax":m.budget_avax}),
            None,
        );
        s.set_phase(id, MissionPhase::Planning);
        emit(
            "mission.planned",
            "buyer",
            "Task budgets allocated",
            json!({"tasks":m.tasks}),
            None,
        );
        for t in m.tasks {
            let n = t.task_id;
            let role = t.kind.specialist_role();
            let agent = c.role_address(role);
            let price = t.max_budget_avax;
            s.set_phase(id, MissionPhase::Bidding);
            s.update_task(id, n, |x| {
                x.specialist = Some(agent.to_string());
                x.price_avax = Some(price.clone());
                x.status = TaskStatus::Assigned
            });
            emit(
                "proposal.accepted",
                "buyer",
                &t.title,
                json!({"specialist":agent,"priceAvax":price}),
                Some(n),
            );
            tokio::time::sleep(Duration::from_millis(c.bid_delay_ms)).await;
            s.set_phase(id, MissionPhase::Executing);
            emit(
                "task.started",
                &role.to_string(),
                &t.title,
                json!({"attempt":1}),
                Some(n),
            );
            let content = format!(
                "Simulation — {}\nScope: {}\n{}",
                t.title,
                m.prompt,
                match t.kind {
                    TaskKind::Audit =>
                        "Review privileged calls and check balances before external transfers.",
                    TaskKind::Remediate =>
                        "Guard privileged calls and update balances before transfers.",
                    TaskKind::Research => "Identify inputs, expected outputs and failure cases.",
                    TaskKind::Develop =>
                        "Validate inputs, process the request and return structured output.",
                    TaskKind::Verify => "Compare expected outputs and exercise invalid inputs.",
                }
            );
            let d = Deliverable {
                task_id: n,
                title: t.title,
                kind: "report".into(),
                language: None,
                deliverable_hash: keccak_hex(&content),
                evidence_hash: keccak_hex(&m.prompt),
                content,
                attempt: 1,
            };
            s.update_task(id, n, |x| {
                x.status = TaskStatus::Submitted;
                x.deliverables.push(d.clone())
            });
            emit(
                "deliverable.submitted",
                &role.to_string(),
                "Report stored",
                json!(d),
                Some(n),
            );
            s.set_phase(id, MissionPhase::Verifying);
            let stored = s.get(id).unwrap();
            let report = &stored.tasks[n as usize - 1].deliverables[0];
            let passed = keccak_hex(&report.content) == d.deliverable_hash;
            emit(
                "verification.completed",
                "verifier",
                "Report integrity checked",
                json!({"passed":passed,"taskId":n}),
                Some(n),
            );
            if !passed {
                let failed = s
                    .update(id, |x| {
                        x.phase = MissionPhase::Error;
                        x.error = Some("Hash mismatch".into())
                    })
                    .unwrap();
                emit(
                    "mission.error",
                    "verifier",
                    "Hash mismatch",
                    json!({"error":failed.error}),
                    Some(n),
                );
                return failed;
            }
            s.set_phase(id, MissionPhase::Settling);
            let simulated = !live(c);
            let (hash, block) = if simulated {
                (
                    simulated_tx_hash(n, &format!("{id}:{}", m.created_at)),
                    None,
                )
            } else {
                let _lock = self.payments.lock().await;
                let Ok(Some(payment)) =
                    tokio::time::timeout(Duration::from_secs(90), transfer(c, agent, &price)).await
                else {
                    let msg = "Fuji transfer unconfirmed. Check buyer history before retrying.";
                    let failed = s
                        .update(id, |x| {
                            x.phase = MissionPhase::Error;
                            x.error = Some(msg.into())
                        })
                        .unwrap();
                    emit("mission.error", "buyer", msg, json!({"error":msg}), Some(n));
                    return failed;
                };
                payment
            };
            s.update_task(id, n, |x| x.status = TaskStatus::Completed);
            s.emit_onchain(
                id,
                "task.settled",
                "verifier",
                if simulated {
                    "Simulated Fuji payment"
                } else {
                    "Confirmed Fuji transfer"
                }
                .into(),
                json!({"paidAvax":price,"specialist":agent,"passed":true,"simulated":simulated}),
                Some(n),
                &hash,
                block,
                c.buyer_address,
                Some(agent),
                &price,
            );
        }
        let result = MissionResult {
            summary: format!(
                "Completed {} simulated tasks for {}",
                s.get(id).unwrap().tasks.len(),
                m.title
            ),
            spent_avax: m.budget_avax,
            refunded_avax: "0".into(),
        };
        let done = s
            .update(id, |x| {
                x.result = Some(result.clone());
                x.phase = MissionPhase::Completed
            })
            .unwrap();
        emit(
            "mission.completed",
            "buyer",
            &result.summary,
            json!(result),
            None,
        );
        done
    }
}
fn view(m: Mission) -> Value {
    let mut v = json!(m);
    v["status"] = if matches!(m.phase, MissionPhase::Completed) {
        json!("settled")
    } else {
        json!(m.phase)
    };
    v["simulated"] = json!(m.ledger.iter().all(|e| e.block_number.is_none()));
    v["deliverables"] = json!(
        m.tasks
            .iter()
            .flat_map(|t| &t.deliverables)
            .collect::<Vec<_>>()
    );
    v
}
pub async fn run(relay: Relayer, r: CreateMissionRequest) -> Result<Value, String> {
    let app = App::new(relay);
    let id = app.create(r)?;
    Ok(view(app.execute(&id).await))
}
pub async fn status(r: &Relayer) -> Value {
    let block = r.block_number().await;
    let c = &r.0;
    json!({"ok":block.is_some(),"network":"Fuji","chainId":c.chain_id,"blockNumber":block,"registryAddress":c.registry_address,"escrowAddress":c.escrow_address,"buyerAddress":c.buyer_address,"forceSimulated":c.force_simulated,"engineMode":if live(c){"live"}else{"simulated"},"port":c.port})
}
async fn health(State(a): State<Shared>) -> Json<Value> {
    let c = &a.relay.0;
    Json(
        json!({"ok":true,"chain_id":c.chain_id,"rpc_mode":if live(c){"live"}else{"sim"},"contracts_configured":c.registry_address.is_some()&&c.escrow_address.is_some(),"uptime_secs":a.started.elapsed().as_secs(),"blockNumber":a.relay.block_number().await,"forgeAvailable":c.forge_path.is_some()}),
    )
}
async fn create(
    State(a): State<Shared>,
    headers: axum::http::HeaderMap,
    Json(mut body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<ApiErrorBody>)> {
    if live(&a.relay.0) {
        let token = std::env::var("MERCURY_PAYMENT_TOKEN").unwrap_or_default();
        if token.is_empty()
            || headers.get("authorization").and_then(|v| v.to_str().ok())
                != Some(format!("Bearer {token}").as_str())
        {
            return Err((
                StatusCode::UNAUTHORIZED,
                Json(ApiErrorBody::new(
                    "unauthorized",
                    "Payment authorization required",
                )),
            ));
        }
    }
    if let Some(obj) = body.as_object_mut() {
        if !obj.contains_key("budgetAvax") {
            if let Some(b) = obj.remove("budget") {
                obj.insert("budgetAvax".into(), b);
            }
        }
        if obj.get("budgetAvax").is_some_and(Value::is_number) {
            obj["budgetAvax"] = json!(obj["budgetAvax"].to_string());
        }
    }
    let id = serde_json::from_value(body)
        .map_err(|e| e.to_string())
        .and_then(|r| a.create(r))
        .map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(ApiErrorBody::new("invalid_request", e)),
            )
        })?;
    let response = json!({"missionId":id,"wsUrl":"/ws"});
    tokio::spawn(async move {
        a.execute(&id).await;
    });
    Ok((StatusCode::ACCEPTED, Json(response)))
}
async fn ws(State(a): State<Shared>, upgrade: WebSocketUpgrade) -> impl IntoResponse {
    let mut rx = a.bus.subscribe();
    upgrade.on_upgrade(move |mut socket| async move {
        loop {
            tokio::select! {
                incoming = socket.recv() => match incoming {
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    _ => continue,
                },
                event = rx.recv() => {
                    let Ok(event) = event else { break };
                    let payload = json!({"event":"mercury","data":event});
                    if socket.send(Message::Text(payload.to_string().into())).await.is_err(){
                        break
                    }
                }
            }
        }
    })
}
async fn agents(State(a): State<Shared>) -> Json<Value> {
    let agents=[WalletRole::Researcher,WalletRole::Developer,WalletRole::Verifier].map(|role|{
let address=a.relay.0.role_address(role).to_string();
json!({"address":address,"name":role.to_string(),"role":role,"active":true,"reputationScore":0,"capabilities":role.to_string(),"endpoint":"","stakeAvax":"0","basePriceAvax":"0","completedJobs":0,"failedJobs":0,"totalEarnedAvax":"0","balanceAvax":"0","snowtraceUrl":snowtrace_address_url(&address)})
});

    Json(json!({"agents":agents}))
}
async fn missions(State(a): State<Shared>) -> Json<Value> {
    let items = a.store.list().into_iter().map(view).collect::<Vec<_>>();
    Json(json!({"missions":items}))
}
async fn detail(
    State(a): State<Shared>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ApiErrorBody>)> {
    a.store.get(&id).map(|m| Json(view(m))).ok_or((
        StatusCode::NOT_FOUND,
        Json(ApiErrorBody::new("not_found", "Unknown mission")),
    ))
}
async fn ledger(State(a): State<Shared>) -> Json<Value> {
    let mut ledger = vec![];
    for m in a.store.list() {
        for entry in m.ledger {
            let mut v = json!(entry);
            v["missionId"] = json!(m.id);
            v["simulated"] = json!(entry.block_number.is_none());
            ledger.push(v)
        }
    }
    Json(json!({"ledger":ledger}))
}
pub fn router(relayer: Relayer) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/health", get(health))
        .route(
            "/api/status",
            get(|State(a): State<Shared>| async move { Json(status(&a.relay).await) }),
        )
        .route("/api/agents", get(agents))
        .route("/api/missions", get(missions).post(create))
        .route("/api/missions/{id}", get(detail))
        .route("/api/ledger", get(ledger))
        .route("/ws", get(ws))
        .layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::predicate(cors_allows))
                .allow_methods([Method::GET, Method::POST])
                .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION]),
        )
        .with_state(App::new(relayer))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;

    #[tokio::test]
    async fn forced_simulation_reports_no_live_block() {
        let mut config = Config::load();
        config.force_simulated = true;
        let response = router(Relayer(config))
            .oneshot(Request::get("/api/status").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(body["ok"], false);
        assert!(body["blockNumber"].is_null());
    }

    #[tokio::test]
    async fn health_reports_deploy_fields() {
        let mut config = Config::load();
        config.force_simulated = true;
        config.registry_address = None;
        config.escrow_address = None;
        let chain_id = config.chain_id;
        let response = router(Relayer(config))
            .oneshot(Request::get("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(body["ok"], true);
        assert_eq!(body["chain_id"], chain_id);
        assert_eq!(body["rpc_mode"], "sim");
        assert_eq!(body["contracts_configured"], false);
        assert!(body["uptime_secs"].is_u64());
    }

    #[tokio::test]
    async fn cors_allows_vercel_and_localhost_only() {
        let mut config = Config::load();
        config.force_simulated = true;
        let app = router(Relayer(config));
        for allowed in [
            "http://localhost:3000",
            "https://mercury-avax.vercel.app",
            "https://mercury-avax-staging.vercel.app",
            "https://mercury-avax-deploy-abc123.vercel.app",
            "https://some-other-project.vercel.app",
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::get("/health")
                        .header("origin", allowed)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                response.headers().get("access-control-allow-origin"),
                Some(&HeaderValue::from_static(allowed)),
                "origin {allowed} should be allowed"
            );
        }
        for denied in [
            "http://localhost:3001",
            "https://evil.example.com",
            "https://vercel.app",
            "https://mercury-avax.vercel.app.evil.com",
            "http://mercury-avax.vercel.app",
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::get("/health")
                        .header("origin", denied)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert!(
                response
                    .headers()
                    .get("access-control-allow-origin")
                    .is_none(),
                "origin {denied} should be denied"
            );
        }
    }
}
