//! Chain engine: the backend speaks to `MercuryRegistry` + `MercuryEscrow`
//! on Avalanche Fuji through two interchangeable implementations of
//! [`ChainEngine`]:
//!
//! * [`LiveEngine`] — alloy provider + per-role signers, real transactions
//!   against the deployed contracts (used when `MERCURY_ESCROW_ADDRESS` is
//!   set and the buyer wallet is funded).
//! * [`SimulatedEngine`] — an in-memory ledger that replicates the exact
//!   contract state machine and validation rules, used as a clean fallback
//!   when the contracts are not configured or the wallets are unfunded.

pub mod live;
pub mod simulated;

use alloy::primitives::{Address, U256};
use async_trait::async_trait;
use std::sync::Arc;

use crate::config::Config;
use crate::types::{TaskStatus, WalletRole};

pub use live::LiveEngine;
pub use simulated::SimulatedEngine;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineMode {
    Live,
    Simulated,
}

impl std::fmt::Display for EngineMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineMode::Live => write!(f, "live"),
            EngineMode::Simulated => write!(f, "simulated"),
        }
    }
}

/// Result of a confirmed transaction.
#[derive(Debug, Clone)]
pub struct TxOutcome {
    pub tx_hash: String,
    pub block_number: Option<u64>,
}

impl TxOutcome {
    pub fn simulated(tx_hash: String, block: u64) -> Self {
        TxOutcome {
            tx_hash,
            block_number: Some(block),
        }
    }
}

/// Mirrors `MercuryRegistry.Agent`.
#[derive(Debug, Clone)]
pub struct ChainAgent {
    pub address: Address,
    pub name: String,
    pub role: String,
    pub capabilities: String,
    pub base_price_wei: U256,
    pub endpoint: String,
    pub stake_wei: U256,
    pub completed_jobs: u64,
    pub failed_jobs: u64,
    pub reputation_score: u64,
    pub total_earned_wei: U256,
    pub active: bool,
}

/// Mirrors `MercuryEscrow.Mission`.
#[derive(Debug, Clone)]
pub struct ChainMission {
    pub id: u64,
    pub buyer: Address,
    pub title: String,
    pub mission_hash: [u8; 32],
    pub deadline: u64,
    pub budget_wei: U256,
    pub reserved_wei: U256,
    pub spent_wei: U256,
    pub refunded_wei: U256,
    pub task_count: u64,
    pub open_tasks: u64,
    pub exists: bool,
}

/// Mirrors `MercuryEscrow.Task`.
#[derive(Debug, Clone)]
pub struct ChainTask {
    pub id: u64,
    pub mission_id: u64,
    pub verifier: Address,
    pub spec_hash: [u8; 32],
    pub max_budget_wei: U256,
    pub max_retries: u8,
    pub retry_count: u8,
    pub status: TaskStatus,
    pub specialist: Address,
    pub price_wei: U256,
    pub accepted_proposal_id: u64,
    pub deliverable_hash: [u8; 32],
    pub evidence_hash: [u8; 32],
    pub verification_hash: [u8; 32],
    pub verification_notes: String,
    pub proposal_count: u64,
}

impl ChainTask {
    pub fn status_label(&self) -> &'static str {
        match self.status {
            TaskStatus::None => "None",
            TaskStatus::Open => "Open",
            TaskStatus::Assigned => "Assigned",
            TaskStatus::Submitted => "Submitted",
            TaskStatus::Completed => "Completed",
            TaskStatus::Failed => "Failed",
            TaskStatus::Cancelled => "Cancelled",
        }
    }
}

/// Mirrors `MercuryEscrow.Proposal`.
#[derive(Debug, Clone)]
pub struct ChainProposal {
    pub id: u64,
    pub task_id: u64,
    pub agent: Address,
    pub price_wei: U256,
    pub proposal_hash: [u8; 32],
}

#[derive(Debug, thiserror::Error)]
pub enum ChainError {
    #[error("transaction failed: {0}")]
    TxFailed(String),
    #[error("chain not available: {0}")]
    Unavailable(String),
    #[error("contract call reverted: {0}")]
    Reverted(String),
}

#[async_trait]
pub trait ChainEngine: Send + Sync {
    fn mode(&self) -> EngineMode;
    /// Human-readable note about why this engine mode was chosen.
    fn note(&self) -> &str;
    fn chain_id(&self) -> u64;
    fn rpc_url(&self) -> String;
    fn registry_address(&self) -> Option<Address>;
    fn escrow_address(&self) -> Option<Address>;
    fn role_address(&self, role: WalletRole) -> Address;

    async fn block_number(&self) -> Option<u64>;
    async fn balance_of(&self, address: Address) -> U256;
    async fn escrow_balance(&self) -> U256;
    async fn role_balance(&self, role: WalletRole) -> U256 {
        self.balance_of(self.role_address(role)).await
    }

    /// All registered agents (active and inactive).
    async fn agents(&self) -> Vec<ChainAgent>;
    /// Ensures the four default marketplace agents are registered.
    async fn ensure_agents_registered(&self) -> Result<(), ChainError>;

    async fn create_mission(
        &self,
        title: &str,
        mission_hash: [u8; 32],
        deadline: u64,
        budget_wei: U256,
    ) -> Result<(u64, TxOutcome), ChainError>;

    async fn create_task(
        &self,
        mission_id: u64,
        verifier: Address,
        spec_hash: [u8; 32],
        max_budget_wei: U256,
        max_retries: u8,
    ) -> Result<(u64, TxOutcome), ChainError>;

    /// `role` is the bidding specialist's wallet.
    async fn submit_proposal(
        &self,
        role: WalletRole,
        task_id: u64,
        price_wei: U256,
        proposal_hash: [u8; 32],
    ) -> Result<(u64, TxOutcome), ChainError>;

    async fn accept_proposal(&self, task_id: u64, proposal_id: u64)
        -> Result<TxOutcome, ChainError>;

    /// `role` is the assigned specialist's wallet.
    async fn submit_deliverable(
        &self,
        role: WalletRole,
        task_id: u64,
        deliverable_hash: [u8; 32],
        evidence_hash: [u8; 32],
    ) -> Result<TxOutcome, ChainError>;

    async fn verify_and_settle(
        &self,
        task_id: u64,
        passed: bool,
        verification_hash: [u8; 32],
        notes: &str,
    ) -> Result<TxOutcome, ChainError>;

    async fn refund_unused_budget(&self, mission_id: u64) -> Result<TxOutcome, ChainError>;

    async fn mission(&self, mission_id: u64) -> Result<ChainMission, ChainError>;
    async fn task(&self, task_id: u64) -> Result<ChainTask, ChainError>;
    async fn task_proposals(&self, task_id: u64) -> Vec<ChainProposal>;
}

/// Builds the engine for the given configuration:
/// * live Fuji when registry + escrow addresses are set and the buyer wallet
///   holds funds;
/// * simulated ledger otherwise (contracts unconfigured, RPC unreachable, or
///   buyer unfunded).
pub async fn detect(config: &Config) -> Arc<dyn ChainEngine> {
    if config.force_simulated {
        tracing::warn!("MERCURY_FORCE_SIMULATED set: using the simulated ledger");
        return Arc::new(SimulatedEngine::new(
            config,
            "forced by MERCURY_FORCE_SIMULATED",
        ));
    }
    match (config.registry_address, config.escrow_address) {
        (Some(registry), Some(escrow)) => {
            tracing::info!(
                "contracts configured (registry={registry}, escrow={escrow}); probing Fuji"
            );
            match LiveEngine::connect(config, registry, escrow).await {
                Ok(engine) => {
                    let balance = engine.balance_of(config.buyer_address).await;
                    if balance.is_zero() {
                        tracing::warn!(
                            "buyer wallet {:#x} has no Fuji AVAX: falling back to the simulated ledger",
                            config.buyer_address
                        );
                        Arc::new(SimulatedEngine::new(
                            config,
                            "buyer wallet unfunded on Fuji",
                        ))
                    } else {
                        tracing::info!(
                            "live Fuji engine ready (buyer balance: {} AVAX)",
                            crate::util::format_avax(balance)
                        );
                        Arc::new(engine)
                    }
                }
                Err(e) => {
                    tracing::warn!("Fuji unavailable ({e}): falling back to the simulated ledger");
                    Arc::new(SimulatedEngine::new(config, &format!("Fuji unavailable ({e})")))
                }
            }
        }
        _ => {
            tracing::info!("MERCURY_ESCROW_ADDRESS not set: using the simulated ledger");
            Arc::new(SimulatedEngine::new(
                config,
                "MERCURY_ESCROW_ADDRESS not set",
            ))
        }
    }
}
