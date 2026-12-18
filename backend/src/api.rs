use crate::relayer::Relayer;
use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn router(relayer: Relayer) -> Router {
    Router::new()
        .route("/api/status", get(status))
        .with_state(Arc::new(relayer))
}

async fn status(State(relayer): State<Arc<Relayer>>) -> Json<Value> {
    let block = relayer.block_number().await;
    Json(json!({"ok":block.is_some(),"chainId":relayer.0.chain_id,"blockNumber":block}))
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
}
