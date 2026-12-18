use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use mercury::{api, config::Config, relayer::Relayer};
use serde_json::{Value, json};
use tokio::time::{Duration, sleep, timeout};
use tower::ServiceExt;
fn app() -> Router {
    let mut config = Config::load();
    config.force_simulated = true;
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
    serde_json::from_slice(&to_bytes(response.into_body(), 100000).await.unwrap()).unwrap()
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
    assert_eq!(mission["deliverables"].as_array().unwrap().len(), 3);
    let ledger = call(&app, "/api/ledger", None).await;
    assert_eq!(ledger["ledger"].as_array().unwrap().len(), 3);
    assert_eq!(ledger["ledger"][0]["missionId"], id);
}
