use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use mercury::{
    api,
    config::{
        Config, DEFAULT_DEVELOPER_ADDRESS, DEFAULT_RESEARCHER_ADDRESS, DEFAULT_VERIFIER_ADDRESS,
    },
    relayer::Relayer,
};
use serde_json::{Value, json};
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
/// Polls mission detail until the mission reaches a terminal state.
async fn wait_for_settled(app: &Router, id: &str) -> Value {
    let mission = timeout(Duration::from_secs(5), async {
        loop {
            let m = call(app, &format!("/api/missions/{id}"), None).await;
            if m["status"] == "settled" || m["status"] == "error" {
                break m;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(mission["status"], "settled", "mission ended in error: {mission}");
    mission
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
        assert!(score <= 1000, "reputationScore within 0..=1000, got {score}");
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
