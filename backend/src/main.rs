use clap::Parser;
use mercury::{api, config::Config, relayer::Relayer};
use serde_json::json;
#[derive(Parser)]
enum Command {
    Serve {
        #[arg(long)]
        port: Option<u16>,
    },
    Status,
    Run {
        #[arg(long,value_parser=["audit","mission"])]
        mode: String,
        #[arg(long)]
        prompt: String,
        #[arg(long)]
        budget: String,
    },
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cmd = Command::parse();
    let relay = Relayer(Config::load());
    match cmd {
        Command::Serve { port } => {
            // 0.0.0.0 so the container port is reachable from outside (Railway,
            // Render, Vercel); not 127.0.0.1.
            let listener =
                tokio::net::TcpListener::bind(("0.0.0.0", port.unwrap_or(relay.0.port))).await?;
            axum::serve(listener, api::router(relay)).await?;
        }
        Command::Status => println!(
            "{}",
            serde_json::to_string_pretty(&api::status(&relay).await)?
        ),
        Command::Run {
            mode,
            prompt,
            budget,
        } => {
            let request =
                serde_json::from_value(json!({"mode":mode,"prompt":prompt,"budgetAvax":budget}))?;
            let result = api::run(relay, request).await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
    }
    Ok(())
}
