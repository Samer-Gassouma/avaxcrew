//! API and domain types for the MERCURY backend.
//!
//! The wire format mirrors `shared/types.ts` and CONTEXT.md section 5:
//! JSON everywhere, AVAX amounts are decimal strings, fields are camelCase.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// audit = Smart-Contract Invariant Verification & Auto-Remediation;
/// mission = general Research -> Build -> Verify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MissionMode {
    Audit,
    Mission,
}

impl std::fmt::Display for MissionMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MissionMode::Audit => write!(f, "audit"),
            MissionMode::Mission => write!(f, "mission"),
        }
    }
}

/// Mirrors MercuryEscrow.TaskStatus onchain (index = enum value).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    None,
    Open,
    Assigned,
    Submitted,
    Completed,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn from_u8(v: u8) -> TaskStatus {
        match v {
            1 => TaskStatus::Open,
            2 => TaskStatus::Assigned,
            3 => TaskStatus::Submitted,
            4 => TaskStatus::Completed,
            5 => TaskStatus::Failed,
            6 => TaskStatus::Cancelled,
            _ => TaskStatus::None,
        }
    }
}

/// Backend-side lifecycle of a mission, finer than the onchain state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MissionPhase {
    Created,
    Planning,
    Bidding,
    Executing,
    Verifying,
    Remediating,
    Settling,
    Completed,
    Refunded,
    Error,
}

impl std::fmt::Display for MissionPhase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            MissionPhase::Created => "created",
            MissionPhase::Planning => "planning",
            MissionPhase::Bidding => "bidding",
            MissionPhase::Executing => "executing",
            MissionPhase::Verifying => "verifying",
            MissionPhase::Remediating => "remediating",
            MissionPhase::Settling => "settling",
            MissionPhase::Completed => "completed",
            MissionPhase::Refunded => "refunded",
            MissionPhase::Error => "error",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
    Info,
}

/// Role of a wallet on the chain (buyer signs mission/task/accept/refund,
/// specialists sign proposals/deliverables, verifier signs settlement).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WalletRole {
    Buyer,
    Researcher,
    Developer,
    Verifier,
}

impl std::fmt::Display for WalletRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WalletRole::Buyer => write!(f, "buyer"),
            WalletRole::Researcher => write!(f, "researcher"),
            WalletRole::Developer => write!(f, "developer"),
            WalletRole::Verifier => write!(f, "verifier"),
        }
    }
}

/// Kind of work a task represents. audit/remediate drive Mode A,
/// research/develop/verify drive Mode B.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    Research,
    Audit,
    Develop,
    Remediate,
    Verify,
}

impl TaskKind {
    /// The specialist role that executes this kind of task.
    pub fn specialist_role(self) -> WalletRole {
        match self {
            TaskKind::Research | TaskKind::Audit => WalletRole::Researcher,
            TaskKind::Develop | TaskKind::Remediate => WalletRole::Developer,
            TaskKind::Verify => WalletRole::Verifier,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub address: String,
    pub name: String,
    pub role: String,
    pub capabilities: String,
    /// Decimal AVAX string.
    pub base_price_avax: String,
    pub endpoint: String,
    pub stake_avax: String,
    pub completed_jobs: u64,
    pub failed_jobs: u64,
    /// 0..1000, starts at 100.
    pub reputation_score: u64,
    pub total_earned_avax: String,
    pub active: bool,
    /// Wallet balance, decimal AVAX string.
    pub balance_avax: String,
    pub snowtrace_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalInfo {
    pub proposal_id: u64,
    pub task_id: u64,
    pub agent: String,
    pub agent_name: String,
    pub price_avax: String,
    pub proposal_hash: String,
    pub summary: String,
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationReport {
    pub task_id: u64,
    pub passed: bool,
    /// "forge" for deterministic Foundry runs, "checks" for general acceptance checks.
    pub kind: String,
    pub command: String,
    pub exit_code: Option<i32>,
    pub output: String,
    pub checks: Vec<CheckResult>,
    pub verification_hash: String,
    pub notes: String,
    pub attempt: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deliverable {
    pub task_id: u64,
    pub kind: String, // "report" | "source" | "patch" | "test" | "artifact"
    pub title: String,
    /// Markdown or source code.
    pub content: String,
    pub language: Option<String>,
    pub deliverable_hash: String,
    pub evidence_hash: String,
    pub attempt: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub title: String,
    pub severity: Severity,
    pub description: String,
    pub invariant: String,
    pub proven: bool,
    pub remediated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskInfo {
    pub task_id: u64,
    pub mission_id: u64,
    pub title: String,
    pub kind: TaskKind,
    pub status: TaskStatus,
    pub verifier: String,
    pub specialist: Option<String>,
    pub price_avax: Option<String>,
    pub max_budget_avax: String,
    pub max_retries: u8,
    pub retry_count: u8,
    pub proposals: Vec<ProposalInfo>,
    pub deliverables: Vec<Deliverable>,
    pub verifications: Vec<VerificationReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub step: String,
    pub tx_hash: String,
    pub snowtrace_url: String,
    pub block_number: Option<u64>,
    pub from: String,
    pub to: Option<String>,
    pub value_avax: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionResult {
    pub summary: String,
    pub spent_avax: String,
    pub refunded_avax: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mission {
    #[serde(skip)]
    pub events: Vec<MercuryEvent>,
    pub id: String,
    pub onchain_mission_id: Option<u64>,
    pub mode: MissionMode,
    pub title: String,
    pub prompt: String,
    pub budget_avax: String,
    pub phase: MissionPhase,
    pub target_id: Option<String>,
    pub tasks: Vec<TaskInfo>,
    pub findings: Vec<Finding>,
    pub ledger: Vec<LedgerEntry>,
    pub result: Option<MissionResult>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateMissionRequest {
    pub mode: MissionMode,
    pub title: Option<String>,
    pub prompt: String,
    pub budget_avax: String,
    /// audit mode: preset target id ("access-control-vault" |
    /// "accounting-pool" | "treasury-vault") or omit when source is given.
    pub target_id: Option<String>,
    /// audit mode: custom Solidity source.
    pub source: Option<String>,
    pub max_retries: Option<u8>,
    pub deadline_minutes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusResponse {
    pub ok: bool,
    pub chain_id: u64,
    pub network: String,
    pub rpc_url: String,
    pub registry_address: Option<String>,
    pub escrow_address: Option<String>,
    pub escrow_balance_avax: String,
    pub contracts_deployed: bool,
    pub forge_available: bool,
    pub llm_provider: String,
    pub agents: Vec<AgentInfo>,
    /// Extra debugging fields (not part of shared/types.ts).
    pub engine_mode: String,
    pub engine_note: String,
    pub buyer_address: String,
    pub buyer_balance_avax: String,
    pub block_number: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetTarget {
    pub id: String,
    pub name: String,
    pub contract_name: String,
    pub file: String,
    pub known_issue: String,
    pub invariant: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionPreset {
    pub id: String,
    pub mode: MissionMode,
    pub title: String,
    pub prompt: String,
    pub budget_avax: String,
    pub target_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainRef {
    pub tx_hash: String,
    pub snowtrace_url: String,
    pub block_number: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MercuryEvent {
    pub seq: u64,
    pub mission_id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub timestamp: String,
    pub actor: String,
    pub message: String,
    pub task_id: Option<u64>,
    pub chain: Option<ChainRef>,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsServerMessage {
    pub event: String, // "snapshot" | "mercury" | "done"
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotData {
    pub mission: Mission,
    pub events: Vec<MercuryEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoneData {
    pub mission_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeVerifyRequest {
    pub source: String,
    pub test: String,
    pub contract_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiErrorBody {
    pub error: ApiErrorInner,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiErrorInner {
    pub code: String,
    pub message: String,
}

impl ApiErrorBody {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        ApiErrorBody {
            error: ApiErrorInner {
                code: code.to_string(),
                message: message.into(),
            },
        }
    }
}
