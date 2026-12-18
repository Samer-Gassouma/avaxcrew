//! Environment configuration loaded from `backend/.env` (via dotenvy) with
//! sane defaults so the backend runs out of the box in simulated mode.
//!
//! Private keys are only ever read from the environment; they are never
//! logged or serialized.

use alloy::primitives::Address;
use std::path::PathBuf;

/// Default public addresses of the four marketplace roles (CONTEXT.md §3).
/// These are used by the simulated ledger when no .env is present, so the
/// marketplace always has discoverable agents.
pub const DEFAULT_BUYER_ADDRESS: &str = "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8";
pub const DEFAULT_RESEARCHER_ADDRESS: &str = "0x593E9e246277a413CaD5A1fc4cD87391604461aB";
pub const DEFAULT_DEVELOPER_ADDRESS: &str = "0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7";
pub const DEFAULT_VERIFIER_ADDRESS: &str = "0x375D6b9161C1Cd82129d2AE989a162E4B7084809";

pub const FUJI_CHAIN_ID: u64 = 43113;
pub const FUJI_RPC_URL: &str = "https://api.avax-test.network/ext/bc/C/rpc";

/// Live Fuji C-Chain deployment (published in README.md / SUBMISSION.md).
/// The deployed bytecode at these addresses matches
/// `contracts/out/{MercuryRegistry,MercuryEscrow}.sol/*.json`; the ABI
/// selectors the engine encodes are asserted in
/// `orchestrator::tests::fuji_contract_selectors_match_deployed_abi`.
pub const FUJI_REGISTRY_ADDRESS: &str = "0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6";
pub const FUJI_ESCROW_ADDRESS: &str = "0xa40Eba23edafa19122d79A25C8b655D82d3AFA33";

#[derive(Debug, Clone)]
pub struct Config {
    pub fuji_rpc_url: String,
    pub chain_id: u64,
    pub port: u16,
    pub cors_origin: String,
    pub registry_address: Option<Address>,
    pub escrow_address: Option<Address>,
    pub buyer_address: Address,
    pub researcher_address: Address,
    pub developer_address: Address,
    pub verifier_address: Address,
    pub buyer_private_key: Option<String>,
    pub researcher_private_key: Option<String>,
    pub developer_private_key: Option<String>,
    pub verifier_private_key: Option<String>,
    pub llm_provider: String,
    pub deepseek_api_key: Option<String>,
    pub deepseek_model: String,
    pub openai_api_key: Option<String>,
    pub openai_model: String,
    /// Force the simulated ledger even when contracts are configured.
    pub force_simulated: bool,
    /// Forge binary override; empty means auto-detect.
    pub forge_path: Option<String>,
    /// forge-std library path override; empty means auto-detect.
    pub forge_std_path: Option<String>,
    /// Default mission deadline in minutes.
    pub mission_deadline_minutes: u64,
    /// Delay between specialist bids (demo pacing); 0 in tests.
    pub bid_delay_ms: u64,
}

impl Config {
    /// Loads `backend/.env` from the current directory or the backend/
    /// subdirectory (searched relative to cwd), then reads process env.
    pub fn load() -> Self {
        for candidate in [".env", "backend/.env", "../.env"] {
            let path = PathBuf::from(candidate);
            if path.is_file() {
                let _ = dotenvy::from_path(&path);
                break;
            }
        }
        let _ = dotenvy::dotenv();

        Self::from_env()
    }

    fn from_env() -> Self {
        let env = |k: &str| std::env::var(k).ok();
        let env_or = |k: &str, d: &str| {
            env(k)
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| d.to_string())
        };

        let llm_provider = env_or("LLM_PROVIDER", "auto");
        let (llm_provider, deepseek_key, openai_key) = match llm_provider.as_str() {
            "deepseek" => (llm_provider, env("DEEPSEEK_API_KEY"), None),
            "openai" => (llm_provider, None, env("OPENAI_API_KEY")),
            "none" => (llm_provider, None, None),
            // auto: prefer DeepSeek, fall back to OpenAI, else deterministic.
            _ => {
                if env("DEEPSEEK_API_KEY").is_some() {
                    ("deepseek".to_string(), env("DEEPSEEK_API_KEY"), None)
                } else if env("OPENAI_API_KEY").is_some() {
                    ("openai".to_string(), None, env("OPENAI_API_KEY"))
                } else {
                    ("none".to_string(), None, None)
                }
            }
        };

        Config {
            fuji_rpc_url: env_or("FUJI_RPC_URL", FUJI_RPC_URL),
            chain_id: env("CHAIN_ID")
                .and_then(|v| v.parse().ok())
                .unwrap_or(FUJI_CHAIN_ID),
            port: env("MERCURY_PORT")
                // Hosting platforms (Railway, Render) inject $PORT; honor it
                // unless MERCURY_PORT is set explicitly.
                .or_else(|| env("PORT"))
                .and_then(|v| v.parse().ok())
                .unwrap_or(8000),
            cors_origin: env_or("CORS_ORIGIN", "http://localhost:3000"),
            registry_address: env("MERCURY_REGISTRY_ADDRESS").and_then(|v| v.parse().ok()),
            escrow_address: env("MERCURY_ESCROW_ADDRESS").and_then(|v| v.parse().ok()),
            buyer_address: env_or("BUYER_ADDRESS", DEFAULT_BUYER_ADDRESS)
                .parse()
                .unwrap_or_else(|_| DEFAULT_BUYER_ADDRESS.parse().unwrap()),
            researcher_address: env_or("RESEARCHER_ADDRESS", DEFAULT_RESEARCHER_ADDRESS)
                .parse()
                .unwrap_or_else(|_| DEFAULT_RESEARCHER_ADDRESS.parse().unwrap()),
            developer_address: env_or("DEVELOPER_ADDRESS", DEFAULT_DEVELOPER_ADDRESS)
                .parse()
                .unwrap_or_else(|_| DEFAULT_DEVELOPER_ADDRESS.parse().unwrap()),
            verifier_address: env_or("VERIFIER_ADDRESS", DEFAULT_VERIFIER_ADDRESS)
                .parse()
                .unwrap_or_else(|_| DEFAULT_VERIFIER_ADDRESS.parse().unwrap()),
            buyer_private_key: env("BUYER_PRIVATE_KEY"),
            researcher_private_key: env("RESEARCHER_PRIVATE_KEY"),
            developer_private_key: env("DEVELOPER_PRIVATE_KEY"),
            verifier_private_key: env("VERIFIER_PRIVATE_KEY"),
            llm_provider,
            deepseek_api_key: deepseek_key,
            deepseek_model: env_or("DEEPSEEK_MODEL", "deepseek-chat"),
            openai_api_key: openai_key,
            openai_model: env_or("OPENAI_MODEL", "gpt-4o-mini"),
            force_simulated: env("MERCURY_FORCE_SIMULATED")
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")),
            forge_path: env("FORGE_PATH").filter(|v| !v.is_empty()),
            forge_std_path: env("FORGE_STD_PATH"),
            mission_deadline_minutes: env("MISSION_DEADLINE_MINUTES")
                .and_then(|v| v.parse().ok())
                .unwrap_or(60),
            bid_delay_ms: env("MERCURY_BID_DELAY_MS")
                .and_then(|v| v.parse().ok())
                .unwrap_or(250),
        }
    }

    /// The address of the wallet for a marketplace role.
    pub fn role_address(&self, role: crate::types::WalletRole) -> Address {
        match role {
            crate::types::WalletRole::Buyer => self.buyer_address,
            crate::types::WalletRole::Researcher => self.researcher_address,
            crate::types::WalletRole::Developer => self.developer_address,
            crate::types::WalletRole::Verifier => self.verifier_address,
        }
    }

    /// The private key for a role, if configured.
    pub fn role_private_key(&self, role: crate::types::WalletRole) -> Option<&str> {
        match role {
            crate::types::WalletRole::Buyer => self.buyer_private_key.as_deref(),
            crate::types::WalletRole::Researcher => self.researcher_private_key.as_deref(),
            crate::types::WalletRole::Developer => self.developer_private_key.as_deref(),
            crate::types::WalletRole::Verifier => self.verifier_private_key.as_deref(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Fuji defaults and the published live deployment addresses must
    /// stay in sync with the deployed contracts (chain id 43113).
    #[test]
    fn fuji_chain_id_and_deployment_constants() {
        assert_eq!(FUJI_CHAIN_ID, 43113);
        assert_eq!(format!("{:#x}", FUJI_CHAIN_ID), "0xa869");
        assert_eq!(FUJI_RPC_URL, "https://api.avax-test.network/ext/bc/C/rpc");

        let registry: Address = FUJI_REGISTRY_ADDRESS.parse().expect("registry address");
        let escrow: Address = FUJI_ESCROW_ADDRESS.parse().expect("escrow address");
        assert_ne!(registry, escrow);
        assert_ne!(registry, Address::ZERO);
        assert_ne!(escrow, Address::ZERO);
    }
}
