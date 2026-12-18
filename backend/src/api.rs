use crate::{
    agents::BuyerAgent,
    orchestrator as engine,
    relayer::Relayer,
    types::{ApiErrorBody, CreateMissionRequest, WalletRole},
    util::snowtrace_address_url,
};
use axum::{
    Json, Router,
    extract::{Path, State, WebSocketUpgrade, ws::Message},
    http::{HeaderValue, Method, StatusCode, header, request::Parts as RequestParts},
    response::IntoResponse,
    routing::get,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast;
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::config::{Config, FUJI_CHAIN_ID};
fn live(c: &Config) -> bool {
    !c.force_simulated && std::env::var("MERCURY_LIVE_PAYMENTS").as_deref() == Ok("1")
}

fn fuji_ready(c: &Config) -> bool {
    c.chain_id == FUJI_CHAIN_ID
        && c.registry_address.is_some_and(|a| !a.is_zero())
        && c.escrow_address.is_some_and(|a| !a.is_zero())
        && [
            WalletRole::Buyer,
            WalletRole::Verifier,
            WalletRole::Researcher,
            WalletRole::Developer,
        ]
        .into_iter()
        .all(|role| {
            c.role_private_key(role)
                .and_then(|k| engine::Signer::from_private_key(k).ok())
                .is_some_and(|s| {
                    s.address
                        .eq_ignore_ascii_case(&c.role_address(role).to_string())
                })
        })
}

struct Record {
    pending: Option<engine::CreateMissionRequest>,
    view: Value,
    events: Vec<engine::MissionEvent>,
}
impl Record {
    fn snapshot(&self) -> Value {
        let mut v = self.view.clone();
        v["events"] = json!(self.events);
        v
    }
}
struct Missions {
    records: Mutex<BTreeMap<String, Record>>,
    bus: broadcast::Sender<engine::MissionEvent>,
}
impl engine::EventSink for Missions {
    fn emit(&self, e: engine::MissionEvent) {
        if let Some(record) = self
            .records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_mut(&e.mission_id)
        {
            record.events.push(e.clone());
        }
        let _ = self.bus.send(e);
    }
}
pub(crate) struct App {
    relay: Relayer,
    missions: Arc<Missions>,
    engine: engine::Orchestrator,
    execution: tokio::sync::Mutex<()>,
    started: std::time::Instant,
}
pub(crate) type Shared = Arc<App>;
impl App {
    fn new(relay: Relayer) -> Shared {
        let missions = Arc::new(Missions {
            records: Default::default(),
            bus: broadcast::channel(4096).0,
        });
        let c = &relay.0;
        let mut cfg = engine::MercuryConfig::from_env();
        cfg.simulate_only = !live(c) || !fuji_ready(c);
        cfg.rpc_url = c.fuji_rpc_url.clone();
        cfg.chain_id = c.chain_id;
        cfg.registry_address = c
            .registry_address
            .map(|v| v.to_string())
            .unwrap_or_default();
        cfg.escrow_address = c.escrow_address.map(|v| v.to_string()).unwrap_or_default();
        cfg.buyer_address = c.buyer_address.to_string();
        cfg.verifier_address = c.verifier_address.to_string();
        cfg.buyer_key = c.buyer_private_key.clone();
        cfg.verifier_key = c.verifier_private_key.clone();
        cfg.researcher_key = c.researcher_private_key.clone();
        cfg.developer_key = c.developer_private_key.clone();
        cfg.llm_provider = c.llm_provider.clone();
        cfg.openai_key = c.openai_api_key.clone();
        cfg.deepseek_key = c.deepseek_api_key.clone();
        cfg.openai_model = c.openai_model.clone();
        cfg.deepseek_model = c.deepseek_model.clone();
        cfg.deadline_minutes = c.mission_deadline_minutes;
        let engine = engine::Orchestrator::configured(cfg, missions.clone());
        Arc::new(Self {
            relay,
            missions,
            engine,
            execution: Default::default(),
            started: std::time::Instant::now(),
        })
    }
    pub(crate) fn relay(&self) -> &Relayer {
        &self.relay
    }
    pub(crate) fn agents_payload(&self) -> Value {
        let agents=[WalletRole::Researcher,WalletRole::Developer,WalletRole::Verifier].map(|role|{
let address=self.relay.0.role_address(role).to_string();
json!({"address":address,"name":role.to_string(),"role":role,"active":true,"reputationScore":0,"capabilities":role.to_string(),"endpoint":"","stakeAvax":"0","basePriceAvax":"0","completedJobs":0,"failedJobs":0,"totalEarnedAvax":"0","balanceAvax":"0","snowtraceUrl":snowtrace_address_url(&address)})
});
        json!({"agents":agents})
    }
    pub(crate) fn mission_snapshot(&self, id: &str) -> Option<Value> {
        self.missions
            .records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(id)
            .map(Record::snapshot)
    }
    pub(crate) fn metrics_payload(&self) -> Value {
        let c = &self.relay.0;
        let records = self
            .missions
            .records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let total_missions = records.len();
        let mut mode_a_missions = 0;
        let mut mode_b_missions = 0;
        let mut completed_missions = 0;
        let mut total_escrow_wei = 0u128;
        for record in records.values() {
            match record.view["mode"].as_str() {
                Some("audit") => mode_a_missions += 1,
                Some("mission") => mode_b_missions += 1,
                _ => {}
            }
            if record.view["status"] == "settled" {
                completed_missions += 1;
            }
            if let Some(budget) = record.view["budgetAvax"].as_str()
                && let Ok(wei) = engine::avax_to_wei(budget)
            {
                total_escrow_wei = total_escrow_wei.saturating_add(wei);
            }
        }
        let active_agents = [
            WalletRole::Researcher,
            WalletRole::Developer,
            WalletRole::Verifier,
        ]
        .len();
        json!({
            "total_missions": total_missions,
            "mode_a_missions": mode_a_missions,
            "mode_b_missions": mode_b_missions,
            "completed_missions": completed_missions,
            "active_agents": active_agents,
            "total_escrow_avax": engine::wei_to_avax(total_escrow_wei),
            "chain_id": c.chain_id,
            "forge_available": crate::verifier::forge_available_with(c.forge_path.as_deref().map(std::path::Path::new)),
        })
    }
    pub(crate) fn create(&self, mut r: CreateMissionRequest) -> Result<String, String> {
        if matches!(r.mode, crate::types::MissionMode::Audit)
            && r.source.is_none()
            && r.target_id.is_none()
        {
            r.target_id = Some("access-control-vault".into());
        }
        let budget = engine::avax_to_wei(&r.budget_avax).map_err(|e| e.to_string())?;
        if r.prompt.trim().is_empty()
            || !(4..=u128::MAX / 10000).contains(&budget)
            || r.deadline_minutes.unwrap_or_default() > u64::MAX / 120
        {
            return Err("Invalid prompt, deadline or budget".into());
        }
        let plan = BuyerAgent::offline().decompose_mission(&r)?;
        let req: engine::CreateMissionRequest =
            serde_json::from_value(json!(r)).map_err(|e| e.to_string())?;
        let mut records = self
            .missions
            .records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let id = format!("m_{:02}", records.len() + 1);
        let view = json!({"id":id,"mode":r.mode,"title":plan.title,"prompt":r.prompt,"budgetAvax":r.budget_avax,"targetId":r.target_id,"phase":"created","status":"created","tasks":[],"ledger":[],"deliverables":[]});
        records.insert(
            id.clone(),
            Record {
                pending: Some(req),
                view,
                events: vec![],
            },
        );
        Ok(id)
    }
    pub(crate) fn claim(&self, id: &str) -> Option<Option<engine::CreateMissionRequest>> {
        let mut records = self
            .missions
            .records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let record = records.get_mut(id)?;
        let req = record.pending.take();
        if req.is_some() {
            record.view["status"] = json!("running");
            record.view["phase"] = json!("planning");
        }
        Some(req)
    }
    pub(crate) async fn execute(
        &self,
        id: &str,
        req: engine::CreateMissionRequest,
    ) -> Result<Value, String> {
        // Serialize submissions from shared signing accounts and isolate verification workspaces.
        let _guard = self.execution.lock().await;
        let result = self.engine.run_with_id(id.to_owned(), req).await;
        let mut records = self
            .missions
            .records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let record = records.get_mut(id).ok_or("Mission record missing")?;
        match result {
            Ok(m) => {
                let mut v = json!(m);
                v["status"] = if m
                    .tasks
                    .iter()
                    .all(|t| t.status == engine::TaskStatus::Completed)
                    && matches!(
                        m.phase,
                        engine::MissionPhase::Completed | engine::MissionPhase::Refunded
                    ) {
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
                record.view = v;
            }
            Err(e) => {
                record.view["status"] = json!("error");
                record.view["phase"] = json!("error");
                record.view["error"] = json!(e.to_string());
            }
        }
        Ok(record.snapshot())
    }
}
pub async fn run(relay: Relayer, r: CreateMissionRequest) -> Result<Value, String> {
    let app = App::new(relay);
    let id = app.create(r)?;
    let req = app.claim(&id).flatten().ok_or("Mission unavailable")?;
    app.execute(&id, req).await
}
pub async fn status(r: &Relayer) -> Value {
    let block = r.block_number().await;
    let c = &r.0;
    json!({"ok":block.is_some(),"network":"Fuji","chainId":c.chain_id,"blockNumber":block,"registryAddress":c.registry_address,"escrowAddress":c.escrow_address,"buyerAddress":c.buyer_address,"forceSimulated":c.force_simulated,"engineMode":if live(c) && fuji_ready(c){"live"}else{"simulated"},"port":c.port})
}
async fn openapi_spec() -> Json<Value> {
    Json(crate::openapi::spec())
}
async fn health(State(a): State<Shared>) -> Json<Value> {
    let c = &a.relay.0;
    Json(
        json!({"ok":true,"chain_id":c.chain_id,"rpc_mode":if live(c){"live"}else{"sim"},"contracts_configured":c.registry_address.is_some()&&c.escrow_address.is_some(),"uptime_secs":a.started.elapsed().as_secs(),"blockNumber":a.relay.block_number().await,"forgeAvailable":crate::verifier::forge_available_with(c.forge_path.as_deref().map(std::path::Path::new))}),
    )
}
async fn create(
    State(a): State<Shared>,
    headers: axum::http::HeaderMap,
    Json(mut body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<ApiErrorBody>)> {
    authorize(&a, &headers)?;
    let deferred = body.get("autoRun") == Some(&Value::Bool(false));
    if let Some(obj) = body.as_object_mut() {
        if !obj.contains_key("budgetAvax")
            && let Some(b) = obj.remove("budget")
        {
            obj.insert("budgetAvax".into(), b);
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
    if !deferred {
        return start(a, id);
    }
    Ok((StatusCode::ACCEPTED, Json(response)))
}
type ApiError = (StatusCode, Json<ApiErrorBody>);
fn authorize(a: &App, headers: &axum::http::HeaderMap) -> Result<(), ApiError> {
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
    Ok(())
}
async fn run_id(
    State(a): State<Shared>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    authorize(&a, &headers)?;
    start(a, id)
}
fn start(a: Shared, id: String) -> Result<(StatusCode, Json<Value>), ApiError> {
    let response = json!({"missionId":id,"wsUrl":"/ws"});
    if let Some(req) = a.claim(&id).ok_or_else(unknown)? {
        tokio::spawn(async move {
            if let Err(error) = a.execute(&id, req).await {
                eprintln!("{error}");
            }
        });
    }
    Ok((StatusCode::ACCEPTED, Json(response)))
}
fn unknown() -> ApiError {
    (
        StatusCode::NOT_FOUND,
        Json(ApiErrorBody::new("not_found", "Unknown mission")),
    )
}
async fn ws(State(a): State<Shared>, upgrade: WebSocketUpgrade) -> impl IntoResponse {
    let mut rx = a.missions.bus.subscribe();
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
    Json(a.agents_payload())
}
async fn missions(State(a): State<Shared>) -> Json<Value> {
    let items = a
        .missions
        .records
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .map(Record::snapshot)
        .collect::<Vec<_>>();
    Json(json!({"missions":items}))
}
async fn detail(
    State(a): State<Shared>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ApiErrorBody>)> {
    a.mission_snapshot(&id).map(Json).ok_or_else(unknown)
}
async fn metrics(State(a): State<Shared>) -> Json<Value> {
    Json(a.metrics_payload())
}
async fn ledger(State(a): State<Shared>) -> Json<Value> {
    let mut ledger = vec![];
    for (id, r) in a
        .missions
        .records
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
    {
        for entry in r.view["ledger"].as_array().into_iter().flatten() {
            let mut v = entry.clone();
            v["missionId"] = json!(id);
            v["simulated"] = json!(entry["blockNumber"].is_null());
            ledger.push(v);
        }
    }
    Json(json!({"ledger":ledger}))
}
pub fn router(relayer: Relayer) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/health", get(health))
        .route("/api/openapi.json", get(openapi_spec))
        .route(
            "/api/status",
            get(|State(a): State<Shared>| async move { Json(status(&a.relay).await) }),
        )
        .route("/api/agents", get(agents))
        .route("/api/missions", get(missions).post(create))
        .route("/api/missions/{id}", get(detail))
        .route("/api/ledger", get(ledger))
        .route("/api/metrics", get(metrics))
        .route("/api/missions/{id}/run", axum::routing::post(run_id))
        .route("/mcp", get(crate::mcp::handle_get).post(crate::mcp::handle_post))
        .route("/ws", get(ws))
        .layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::predicate(cors_allows))
                .allow_methods([Method::GET, Method::POST])
                .allow_headers([
                    header::CONTENT_TYPE,
                    header::AUTHORIZATION,
                    header::ACCEPT,
                ]),
        )
        .with_state(App::new(relayer))
}

fn cors_allows(origin: &HeaderValue, _req: &RequestParts) -> bool {
    let Ok(raw) = origin.to_str() else {
        return false;
    };
    let o = raw.trim_end_matches('/').to_ascii_lowercase();
    o == "http://localhost:3000"
        || o == "http://127.0.0.1:3000"
        || is_https_subdomain(&o, "vercel.app")
        || is_https_subdomain(&o, "trycloudflare.com")
}

/// Matches `https://<non-empty-subdomain>.<domain>` with valid DNS labels,
/// rejecting bare domains, other schemes, ports, paths and suffix tricks.
fn is_https_subdomain(origin: &str, domain: &str) -> bool {
    let Some(host) = origin.strip_prefix("https://") else {
        return false;
    };
    let Some(subdomain) = host.strip_suffix(domain) else {
        return false;
    };
    let Some(subdomain) = subdomain.strip_suffix('.') else {
        return false;
    };
    !subdomain.is_empty()
        && subdomain.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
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
    async fn openapi_endpoint_returns_valid_json_spec() {
        let mut config = Config::load();
        config.force_simulated = true;
        let response = router(Relayer(config))
            .oneshot(
                Request::get("/api/openapi.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(
            response.headers().get("content-type"),
            Some(&HeaderValue::from_static("application/json"))
        );
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
        assert_eq!(body["openapi"], "3.1.0");
        assert!(body["info"]["title"].is_string());
        for path in [
            "/health",
            "/api/status",
            "/api/agents",
            "/api/missions",
            "/api/missions/{id}",
            "/api/ledger",
            "/ws",
        ] {
            assert!(body["paths"][path].is_object(), "missing path {path}");
        }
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
        assert!(body["forgeAvailable"].is_boolean());
        assert!(body["uptime_secs"].is_u64());
    }

    #[tokio::test]
    async fn health_reports_configured_forge_path_availability() {
        let dir = std::env::temp_dir().join(format!("mercury-forge-health-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let forge = dir.join("forge");
        std::fs::write(&forge, b"#!/bin/sh\n").unwrap();

        let mut config = Config::load();
        config.force_simulated = true;
        config.forge_path = Some(forge.to_string_lossy().into_owned());
        let response = router(Relayer(config.clone()))
            .oneshot(Request::get("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(body["forgeAvailable"], true);

        config.forge_path = Some(dir.join("missing-forge").to_string_lossy().into_owned());
        let response = router(Relayer(config))
            .oneshot(Request::get("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.unwrap()).unwrap();
        assert_eq!(body["forgeAvailable"], false);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn metrics_reports_protocol_schema() {
        let mut config = Config::load();
        config.force_simulated = true;
        let chain_id = config.chain_id;
        let response = router(Relayer(config))
            .oneshot(Request::get("/api/metrics").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.unwrap()).unwrap();
        assert!(body["total_missions"].is_u64());
        assert!(body["mode_a_missions"].is_u64());
        assert!(body["mode_b_missions"].is_u64());
        assert!(body["completed_missions"].is_u64());
        assert!(body["active_agents"].is_u64());
        assert!(body["total_escrow_avax"].is_string());
        assert_eq!(body["chain_id"], chain_id);
        assert!(body["forge_available"].is_boolean());
    }

    #[tokio::test]
    async fn cors_allows_vercel_trycloudflare_and_localhost_only() {
        let mut config = Config::load();
        config.force_simulated = true;
        let app = router(Relayer(config));
        for allowed in [
            "http://localhost:3000",
            "http://127.0.0.1:3000",
            "https://mercury-avax.vercel.app",
            "https://mercury-avax-samers-projects-e0e34ea8.vercel.app",
            "https://mercury-avax-staging.vercel.app",
            "https://mercury-avax-deploy-abc123.vercel.app",
            "https://some-other-project.vercel.app",
            "https://mercury-avax.trycloudflare.com",
            "https://brave-lion-random-words.trycloudflare.com",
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
            "https://.vercel.app",
            "https://trycloudflare.com",
            "https://evil-trycloudflare.com",
            "https://mercury-avax.trycloudflare.com.evil.com",
            "http://mercury-avax.trycloudflare.com",
            "https://.trycloudflare.com",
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
