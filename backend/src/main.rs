use mercury::{api, config::Config, relayer::Relayer};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let config = Config::load();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", config.port)).await?;
    axum::serve(listener, api::router(Relayer(config))).await
}
