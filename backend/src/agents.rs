//! MERCURY specialist AI agent workers.
//!
//! Three marketplace roles implemented as plain Rust workers:
//!
//! * [`BuyerAgent`] — decomposes a mission (Mode A audit or Mode B general
//!   mission) into priced subtasks. Pricing is always deterministic: fixed
//!   basis-point splits of the mission budget, exact in wei.
//! * [`AuditorResearcherAgent`] — Mode A: structured vulnerability analysis
//!   plus a Foundry invariant test; Mode B: competitor market research report.
//! * [`DeveloperPatcherAgent`] — Mode A: minimal surgical Solidity patch;
//!   Mode B: deployable single-file HTML/CSS landing page.
//!
//! LLM access goes through [`LlmClient`], an OpenAI/DeepSeek-compatible async
//! chat-completion client. When no API key is configured or the network
//! fails, every agent falls back to a deterministic, template- and
//! rule-driven engine so demos never crash and outputs stay reproducible:
//! the same mission input always yields the same deliverable when no LLM is
//! reachable.

use std::time::Duration;

use alloy::primitives::U256;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::Config;
use crate::types::{
    CreateMissionRequest, Deliverable, Finding, MissionMode, Severity, TaskKind, WalletRole,
};
use crate::util::{format_avax, keccak_hex, parse_avax};

/// Default OpenAI-compatible base URLs for the two supported providers.
pub const DEEPSEEK_BASE_URL: &str = "https://api.deepseek.com/v1";
pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

/// Default request timeout for LLM calls, overridable via `LLM_TIMEOUT_SECS`.
pub const DEFAULT_LLM_TIMEOUT_SECS: u64 = 60;

// ---------------------------------------------------------------------------
// Benchmark preset sources (mirrors contracts/src/DemoAuditTargets.sol).
// Embedded so the deterministic fallback can audit and patch the exact
// benchmark contracts even with no network access.
// ---------------------------------------------------------------------------

/// Full benchmark source for both Mode A presets (both contracts plus the
/// shared interface, exactly as shipped in `contracts/src/DemoAuditTargets.sol`).
pub const DEMO_AUDIT_TARGETS_SOURCE: &str = r##"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

// ---------------------------------------------------------------------------
// DEMO BENCHMARK CONTRACTS FOR INVARIANT VERIFICATION & AUTO-REMEDIATION
//
// These two small contracts contain intentional, classic Solidity coding bugs.
// They exist only as benchmark targets for the MERCURY audit demo mode on the
// Avalanche Fuji testnet, where the auditor agent writes a Foundry test that
// checks an invariant and the remediation agent proposes a patch that is then
// re-checked with the same test. Do not reuse this code and do not send real
// funds to these contracts.
// ---------------------------------------------------------------------------

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccessControlVault
/// @notice Demo vault with an owner-managed treasury.
/// Invariant under test: only the owner may change the treasury or sweep funds.
/// Known issue: setTreasury and sweep have no caller check (missing access control).
contract AccessControlVault is IAuditTarget {
    address public owner;
    address public treasury;
    bool public paused;

    error NotOwner();
    error Paused();
    error TransferFailed();

    constructor() {
        owner = msg.sender;
        treasury = msg.sender;
    }

    function deposit() external payable {
        if (paused) revert Paused();
    }

    // BUG: missing owner check.
    function setTreasury(address newTreasury) external {
        treasury = newTreasury;
    }

    // BUG: missing owner check; sends the full balance to the treasury.
    function sweep() external {
        if (paused) revert Paused();
        (bool ok,) = payable(treasury).call{value: address(this).balance}("");
        if (!ok) revert TransferFailed();
    }

    function pause() external {
        if (msg.sender != owner) revert NotOwner();
        paused = true;
    }

    function totalBalance() external view returns (uint256) {
        return address(this).balance;
    }
}

/// @title AccountingPool
/// @notice Demo pooled deposit contract that pays a fixed bonus on withdrawal.
/// Invariant under test: the sum of recorded balances never exceeds the pool balance,
/// and no depositor can withdraw more than it deposited plus its own share of funds.
/// Known issue: the withdrawal bonus is paid out but never debited from the caller's
/// recorded balance, so repeated withdrawals pay out more than was deposited.
contract AccountingPool is IAuditTarget {
    uint256 public constant BONUS_BPS = 2500; // 25% bonus added to each withdrawal

    address public owner;
    bool public paused;
    uint256 public totalAccounted;
    mapping(address => uint256) public balances;

    error NotOwner();
    error Paused();
    error InsufficientBalance();
    error TransferFailed();

    constructor() {
        owner = msg.sender;
    }

    function deposit() external payable {
        if (paused) revert Paused();
        balances[msg.sender] += msg.value;
        totalAccounted += msg.value;
    }

    // BUG: payout = amount + bonus, but only `amount` is debited from the balance.
    function withdraw(uint256 amount) external {
        if (paused) revert Paused();
        if (balances[msg.sender] < amount) revert InsufficientBalance();
        uint256 bonus = (amount * BONUS_BPS) / 10_000;
        balances[msg.sender] -= amount;
        totalAccounted -= amount;
        (bool ok,) = msg.sender.call{value: amount + bonus}("");
        if (!ok) revert TransferFailed();
    }

    function pause() external {
        if (msg.sender != owner) revert NotOwner();
        paused = true;
    }

    function totalBalance() external view returns (uint256) {
        return address(this).balance;
    }
}
"##;

/// Buggy source for the third Mode A preset: the flagship TreasuryVault
/// benchmark (mirrors contracts/test/TreasuryVault.buggy.sol).
pub const TREASURY_VAULT_SOURCE: &str = r##"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title TreasuryVault (Buggy)
/// @notice Demo treasury vault. Anyone may deposit; only the owner may withdraw.
/// Invariant under test: only the owner can move funds out of the vault.
/// Known issue: withdraw() has no caller check (missing access control).
contract TreasuryVault is IAuditTarget {
    address public owner;
    bool public paused;

    error NotOwner();
    error ZeroAddress();
    error Paused();
    error InsufficientFunds();
    error TransferFailed();

    constructor() {
        owner = msg.sender;
    }

    function deposit() external payable {
        if (paused) revert Paused();
    }

    // BUG: missing owner check - any caller can withdraw any amount to any address.
    function withdraw(address to, uint256 amount) external {
        if (paused) revert Paused();
        if (amount > address(this).balance) revert InsufficientFunds();
        (bool ok,) = payable(to).call{value: amount}("");
        if (!ok) revert TransferFailed();
    }

    function pause() external {
        if (msg.sender != owner) revert NotOwner();
        paused = true;
    }

    function transferOwnership(address newOwner) external {
        if (msg.sender != owner) revert NotOwner();
        if (newOwner == address(0)) revert ZeroAddress();
        owner = newOwner;
    }

    function totalBalance() external view returns (uint256) {
        return address(this).balance;
    }
}
"##;

/// Deterministic budget splits, in basis points (sum = 10_000).
/// Mode A: audit 55%, remediate 45%. Mode B: research 30%, develop 55%, verify 15%.
const AUDIT_SPLIT_BPS: [u32; 2] = [5500, 4500];
const MISSION_SPLIT_BPS: [u32; 3] = [3000, 5500, 1500];

// ---------------------------------------------------------------------------
// LLM client
// ---------------------------------------------------------------------------

/// Failure modes of an LLM call. Every variant is recoverable: agents treat
/// any error as a signal to use the deterministic fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlmError {
    /// No API key configured.
    NoApiKey,
    /// Transport-level failure (DNS, timeout, connection refused).
    Http(String),
    /// The provider answered with a non-2xx status.
    BadStatus(u16, String),
    /// The response was not valid JSON or lacked message content.
    Malformed(String),
}

impl std::fmt::Display for LlmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LlmError::NoApiKey => write!(f, "no LLM API key configured"),
            LlmError::Http(e) => write!(f, "LLM request failed: {e}"),
            LlmError::BadStatus(code, body) => write!(f, "LLM returned {code}: {body}"),
            LlmError::Malformed(e) => write!(f, "malformed LLM response: {e}"),
        }
    }
}

impl std::error::Error for LlmError {}

/// Async chat-completion client for any OpenAI-compatible endpoint
/// (OpenAI and DeepSeek share the `/chat/completions` wire format).
///
/// Requests are sent with `temperature: 0` and parsed from
/// `choices[0].message.content`. The client is cheap to clone and safe to
/// share across tasks.
#[derive(Debug, Clone)]
pub struct LlmClient {
    base_url: String,
    api_key: Option<String>,
    model: String,
    http: reqwest::Client,
}

impl LlmClient {
    /// Builds a client from [`Config`]. Priority:
    ///
    /// 1. `LLM_API_KEY` (+ `LLM_BASE_URL`, `LLM_MODEL`) — generic
    ///    OpenAI-compatible override.
    /// 2. `config.llm_provider = "deepseek"` — DeepSeek key and model
    ///    (falls back to the `DEEPSEEK_API_KEY` process env var).
    /// 3. `config.llm_provider = "openai"` — OpenAI key and model
    ///    (falls back to the `OPENAI_API_KEY` process env var).
    /// 4. Otherwise an offline client: every call fails with
    ///    [`LlmError::NoApiKey`] and agents use the deterministic fallback.
    pub fn from_config(config: &Config) -> Self {
        let timeout = Self::timeout_from_env();

        // 1. Generic LLM_API_KEY override wins.
        if let Some(key) = std::env::var("LLM_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
        {
            let base = std::env::var("LLM_BASE_URL")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| OPENAI_BASE_URL.to_string());
            let model = std::env::var("LLM_MODEL")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "gpt-4o-mini".to_string());
            return Self::custom(base, Some(key), model, timeout);
        }

        match config.llm_provider.as_str() {
            "deepseek" => {
                let key = config
                    .deepseek_api_key
                    .clone()
                    .or_else(|| std::env::var("DEEPSEEK_API_KEY").ok())
                    .filter(|k| !k.trim().is_empty());
                Self::custom(
                    DEEPSEEK_BASE_URL,
                    key,
                    config.deepseek_model.clone(),
                    timeout,
                )
            }
            "openai" => {
                let key = config
                    .openai_api_key
                    .clone()
                    .or_else(|| std::env::var("OPENAI_API_KEY").ok())
                    .filter(|k| !k.trim().is_empty());
                Self::custom(OPENAI_BASE_URL, key, config.openai_model.clone(), timeout)
            }
            _ => Self::offline(),
        }
    }

    /// A client that never performs network I/O: agents built on it always
    /// take the deterministic path. Used by tests and when no provider is
    /// configured.
    pub fn offline() -> Self {
        Self::custom(String::new(), None, "deterministic", Duration::from_secs(1))
    }

    /// Builds a client against an explicit endpoint. `api_key: None` yields
    /// an offline client.
    pub fn custom(
        base_url: impl Into<String>,
        api_key: Option<String>,
        model: impl Into<String>,
        timeout: Duration,
    ) -> Self {
        let http = reqwest::Client::builder()
            .timeout(if timeout.is_zero() {
                Duration::from_secs(DEFAULT_LLM_TIMEOUT_SECS)
            } else {
                timeout
            })
            .build()
            .unwrap_or_default();
        LlmClient {
            base_url: base_url.into(),
            api_key: api_key
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty()),
            model: model.into(),
            http,
        }
    }

    fn timeout_from_env() -> Duration {
        let secs = std::env::var("LLM_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_LLM_TIMEOUT_SECS);
        Duration::from_secs(secs)
    }

    /// Whether this client can actually attempt an LLM call.
    pub fn is_configured(&self) -> bool {
        self.api_key.is_some()
    }

    /// Human-readable provider label for reports and events.
    pub fn describe(&self) -> String {
        match self.is_configured() {
            false => "deterministic".to_string(),
            true if self.base_url.contains("deepseek") => "deepseek".to_string(),
            true if self.base_url.contains("openai") => "openai".to_string(),
            true => "custom".to_string(),
        }
    }

    /// One synchronous chat-completion round trip.
    ///
    /// Errors instead of panicking on any failure (missing key, network
    /// failure, bad status, unparsable body) so callers can fall back.
    pub async fn chat(&self, system: &str, user: &str) -> Result<String, LlmError> {
        let key = self.api_key.as_deref().ok_or(LlmError::NoApiKey)?;
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let body = json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user }
            ],
            "temperature": 0
        });

        let resp = self
            .http
            .post(&url)
            .bearer_auth(key)
            .json(&body)
            .send()
            .await
            .map_err(|e| LlmError::Http(e.to_string()))?;

        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| LlmError::Http(e.to_string()))?;

        if !status.is_success() {
            let snippet: String = text.chars().take(300).collect();
            return Err(LlmError::BadStatus(status.as_u16(), snippet));
        }

        let val: Value =
            serde_json::from_str(&text).map_err(|e| LlmError::Malformed(e.to_string()))?;
        val["choices"][0]["message"]["content"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| LlmError::Malformed("missing choices[0].message.content".to_string()))
    }

    /// Chat round trip expecting a JSON document in the reply. Accepts raw
    /// JSON or a fenced ```json code block.
    async fn chat_json<T: for<'de> Deserialize<'de>>(
        &self,
        system: &str,
        user: &str,
    ) -> Result<T, LlmError> {
        let text = self.chat(system, user).await?;
        let trimmed = text.trim();
        let candidates = [
            trimmed.to_string(),
            trimmed
                .trim_start_matches("```json")
                .trim_start_matches("```")
                .trim_end_matches("```")
                .trim()
                .to_string(),
        ];
        let mut last_err = LlmError::Malformed("empty candidate".to_string());
        for candidate in candidates {
            match serde_json::from_str::<T>(&candidate) {
                Ok(v) => return Ok(v),
                Err(e) => last_err = LlmError::Malformed(e.to_string()),
            }
        }
        Err(last_err)
    }
}

// ---------------------------------------------------------------------------
// Buyer agent: mission decomposition
// ---------------------------------------------------------------------------

/// One priced subtask of a decomposed mission.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subtask {
    pub kind: TaskKind,
    pub title: String,
    /// What the specialist must produce; becomes the onchain spec hash input.
    pub spec: String,
    /// Specialist role that executes this kind of work.
    pub role: WalletRole,
    /// Maximum price the buyer will pay for this subtask, decimal AVAX string.
    pub max_budget_avax: String,
    pub max_retries: u8,
}

/// The buyer's decomposition of a mission into priced subtasks.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decomposition {
    pub mode: MissionMode,
    pub title: String,
    pub prompt: String,
    /// Budget requested by the mission creator, verbatim.
    pub total_budget_avax: String,
    /// Exact sum of the subtask budgets (always equals the total budget).
    pub allocated_avax: String,
    pub subtasks: Vec<Subtask>,
    /// Where the plan came from ("deterministic" unless an LLM drafted it).
    pub provider: String,
    /// Human-readable pricing policy.
    pub note: String,
}

/// Splits a wei amount into fixed basis-point shares. The last share takes
/// the remainder so the sum always equals `total` exactly.
fn split_budget(total: U256, bps: &[u32]) -> Result<Vec<U256>, String> {
    let basis_sum: u32 = bps.iter().sum();
    if basis_sum != 10_000 {
        return Err(format!(
            "invalid split: basis points sum to {basis_sum}, expected 10000"
        ));
    }
    let mut shares = Vec::with_capacity(bps.len());
    let mut allocated = U256::ZERO;
    for (i, &p) in bps.iter().enumerate() {
        let share = if i + 1 == bps.len() {
            total
                .checked_sub(allocated)
                .ok_or_else(|| "budget split underflow".to_string())?
        } else {
            total
                .checked_mul(U256::from(p))
                .and_then(|v| v.checked_div(U256::from(basis_sum)))
                .ok_or_else(|| "budget split overflow".to_string())?
        };
        allocated = allocated
            .checked_add(share)
            .ok_or_else(|| "budget split overflow".to_string())?;
        shares.push(share);
    }
    Ok(shares)
}

/// The buyer / orchestrator agent: decomposes missions into priced subtasks.
///
/// Decomposition is fully deterministic (fixed basis-point pricing, fixed
/// task wording) so plan hashes and budgets are reproducible; the LLM client
/// is kept for future spec drafting and is reported in [`Decomposition::provider`].
pub struct BuyerAgent {
    client: LlmClient,
}

impl BuyerAgent {
    pub fn new(config: &Config) -> Self {
        BuyerAgent {
            client: LlmClient::from_config(config),
        }
    }

    pub fn with_client(client: LlmClient) -> Self {
        BuyerAgent { client }
    }

    /// Deterministic buyer: never touches the network.
    pub fn offline() -> Self {
        BuyerAgent {
            client: LlmClient::offline(),
        }
    }

    /// The LLM client this agent uses (exposed for diagnostics).
    pub fn client(&self) -> &LlmClient {
        &self.client
    }

    /// Splits a mission into priced subtasks.
    ///
    /// Mode A (`audit`): audit (55%) + remediate (45%).
    /// Mode B (`mission`): research (30%) + develop (55%) + verify (15%).
    pub fn decompose_mission(&self, req: &CreateMissionRequest) -> Result<Decomposition, String> {
        let total = parse_avax(&req.budget_avax).map_err(|e| format!("invalid budget: {e}"))?;
        let max_retries = req.max_retries.unwrap_or(1);
        let mode = req.mode;

        let (shares, subtask_specs): (&[u32], Vec<(TaskKind, &'static str, String)>) = match mode {
            MissionMode::Audit => {
                let target_ref = match req.target_id.as_deref() {
                    Some(id) => format!("benchmark target `{id}`"),
                    None if req.source.is_some() => "the provided Solidity source".to_string(),
                    None => "the target contract".to_string(),
                };
                (
                    &AUDIT_SPLIT_BPS,
                    vec![
                        (
                            TaskKind::Audit,
                            "Audit the target contract and write a Foundry invariant test proving the issue",
                            format!(
                                "Analyse {target_ref} and produce a structured vulnerability report \
                                 plus a Foundry invariant test that proves the finding against the \
                                 unmodified contract on the EVM."
                            ),
                        ),
                        (
                            TaskKind::Remediate,
                            "Propose a minimal patch that fixes the proven finding without breaking behaviour",
                            format!(
                                "Propose the minimal surgical Solidity patch for {target_ref} that \
                                 fixes the proven finding; all other behaviour must remain unchanged \
                                 and the original functional tests must still pass."
                            ),
                        ),
                    ],
                )
            }
            MissionMode::Mission => (
                &MISSION_SPLIT_BPS,
                vec![
                    (
                        TaskKind::Research,
                        "Research the subject and produce a structured report with sources",
                        format!(
                            "Research \"{}\" and produce a structured report covering at least three \
                             competitors, market opportunities and recommendations.",
                            req.prompt
                        ),
                    ),
                    (
                        TaskKind::Develop,
                        "Build the requested artifact based on the research",
                        format!(
                            "Build the artifact requested in \"{}\" using the research report, \
                             following the report's recommendations.",
                            req.prompt
                        ),
                    ),
                    (
                        TaskKind::Verify,
                        "Independently verify the artifact against the mission requirements",
                        format!(
                            "Independently verify the delivered artifact for \"{}\" against the \
                             mission requirements and the research report.",
                            req.prompt
                        ),
                    ),
                ],
            ),
        };

        let amounts = split_budget(total, shares)?;
        let subtasks = subtask_specs
            .into_iter()
            .zip(amounts.iter())
            .map(|((kind, title, spec), &amount)| Subtask {
                kind,
                title: title.to_string(),
                spec,
                role: kind.specialist_role(),
                max_budget_avax: format_avax(amount),
                max_retries,
            })
            .collect::<Vec<_>>();

        let title = req.title.clone().unwrap_or_else(|| match mode {
            MissionMode::Audit => {
                "Smart-Contract Invariant Verification & Auto-Remediation".to_string()
            }
            MissionMode::Mission => "General Autonomous Mission".to_string(),
        });

        Ok(Decomposition {
            mode,
            title,
            prompt: req.prompt.clone(),
            total_budget_avax: req.budget_avax.clone(),
            allocated_avax: format_avax(allocated_sum(&amounts)),
            subtasks,
            // Decomposition is deterministic by design (fixed basis-point
            // pricing, fixed wording); the LLM client is reserved for future
            // spec drafting.
            provider: "deterministic".to_string(),
            note: format!(
                "Deterministic pricing: fixed basis-point split ({}), exact in wei; \
                 last subtask absorbs rounding so allocated == budget.",
                match mode {
                    MissionMode::Audit => "55% audit / 45% remediate",
                    MissionMode::Mission => "30% research / 55% develop / 15% verify",
                }
            ),
        })
    }
}

fn allocated_sum(amounts: &[U256]) -> U256 {
    amounts.iter().fold(U256::ZERO, |acc, a| acc + *a)
}

// ---------------------------------------------------------------------------
// Specialist task inputs
// ---------------------------------------------------------------------------

/// What the auditor/researcher must work on.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "data")]
pub enum ResearcherTask {
    /// Mode A: audit a benchmark preset or pasted source.
    Audit { target: AuditTarget, spec: String },
    /// Mode B: market research for a general mission.
    Research { topic: String, spec: String },
}

/// The contract under audit in Mode A.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "data")]
pub enum AuditTarget {
    /// Benchmark preset: "access-control-vault", "accounting-pool" or
    /// "treasury-vault".
    Preset { id: String },
    /// Pasted Solidity source.
    Source {
        contract_name: String,
        source: String,
    },
}

/// What the developer/patcher must produce.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "data")]
pub enum DeveloperTask {
    /// Mode A: patch the audited contract.
    Patch {
        source: String,
        contract_name: String,
        findings: Vec<Finding>,
        spec: String,
    },
    /// Mode B: build the landing page from the research.
    LandingPage {
        topic: String,
        research_summary: String,
        spec: String,
    },
}

// ---------------------------------------------------------------------------
// Structured outputs
// ---------------------------------------------------------------------------

/// Structured Mode A audit report.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditReport {
    pub contract_name: String,
    pub summary: String,
    pub findings: Vec<Finding>,
    /// Full Foundry invariant test file source (pragma, imports, invariants).
    pub invariant_test: String,
}

impl AuditReport {
    /// Deterministic markdown rendering of the report.
    pub fn to_markdown(&self) -> String {
        let mut md = String::new();
        md.push_str(&format!(
            "# Smart-Contract Invariant Audit — {}\n\n",
            self.contract_name
        ));
        md.push_str(&format!("{}\n\n", self.summary));
        md.push_str("## Findings\n\n");
        if self.findings.is_empty() {
            md.push_str("No findings.\n\n");
        } else {
            md.push_str("| ID | Severity | Title |\n| --- | --- | --- |\n");
            for f in &self.findings {
                md.push_str(&format!(
                    "| {} | {} | {} |\n",
                    f.id,
                    severity_str(f.severity),
                    f.title
                ));
            }
            md.push('\n');
            for f in &self.findings {
                md.push_str(&format!(
                    "### {} — {} ({})\n\n",
                    f.id,
                    f.title,
                    severity_str(f.severity)
                ));
                md.push_str(&format!("{}\n\n", f.description));
                md.push_str(&format!("**Invariant:** {}\n\n", f.invariant));
            }
        }
        md.push_str("## Foundry invariant test\n\n");
        md.push_str("The test below proves the finding against the unmodified contract:\n\n");
        md.push_str("```solidity\n");
        md.push_str(&self.invariant_test);
        md.push_str("\n```\n");
        md
    }
}

/// One competitor profile in a market research report.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Competitor {
    pub name: String,
    pub url: String,
    pub positioning: String,
    pub features: Vec<String>,
    pub pricing: String,
    pub strengths: Vec<String>,
    pub weaknesses: Vec<String>,
    /// What the mission should learn from this competitor.
    pub takeaway: String,
}

/// Structured Mode B market research report.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResearchReport {
    pub topic: String,
    pub overview: String,
    pub competitors: Vec<Competitor>,
    pub opportunities: Vec<String>,
    pub recommendations: Vec<String>,
    pub sources: Vec<String>,
    /// "deterministic" or "llm:<provider>".
    pub generated_by: String,
}

impl ResearchReport {
    /// Deterministic markdown rendering of the report.
    pub fn to_markdown(&self) -> String {
        let mut md = String::new();
        md.push_str(&format!("# Market Research — {}\n\n", self.topic));
        md.push_str(&format!("{}\n\n", self.overview));
        md.push_str("## Competitor landscape\n\n");
        for (i, c) in self.competitors.iter().enumerate() {
            md.push_str(&format!("### {}. {} ({})\n\n", i + 1, c.name, c.url));
            md.push_str(&format!("**Positioning:** {}\n\n", c.positioning));
            md.push_str("**Key features:** ");
            md.push_str(&c.features.join("; "));
            md.push_str("\n\n");
            md.push_str(&format!("**Pricing:** {}\n\n", c.pricing));
            md.push_str("**Strengths:** ");
            md.push_str(&c.strengths.join("; "));
            md.push_str("\n\n");
            md.push_str("**Weaknesses:** ");
            md.push_str(&c.weaknesses.join("; "));
            md.push_str("\n\n");
            md.push_str(&format!("**Takeaway:** {}\n\n", c.takeaway));
        }
        md.push_str("## Opportunities\n\n");
        for o in &self.opportunities {
            md.push_str(&format!("- {o}\n"));
        }
        md.push_str("\n## Recommendations\n\n");
        for r in &self.recommendations {
            md.push_str(&format!("- {r}\n"));
        }
        md.push_str("\n## Sources\n\n");
        for s in &self.sources {
            md.push_str(&format!("- {s}\n"));
        }
        md.push_str(&format!("\n*Generated by: {}*\n", self.generated_by));
        md
    }
}

/// A deployable single-file landing page.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingPage {
    pub company: String,
    pub tagline: String,
    pub filename: String,
    /// Complete standalone HTML document (inline CSS, no external assets).
    pub html: String,
}

/// Unified output of one specialist run: the deliverable content for the
/// onchain `submitDeliverable` plus the structured payloads the orchestrator
/// needs (findings for `finding.reported`, patched source for re-verification).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentWork {
    pub deliverable: Deliverable,
    pub findings: Vec<Finding>,
    pub invariant_test: Option<String>,
    pub patched_source: Option<String>,
    pub patch_diff: Option<String>,
    pub research_report: Option<ResearchReport>,
    pub landing_page: Option<LandingPage>,
    /// "deterministic" or "llm:<provider>".
    pub provider: String,
}

impl AgentWork {
    /// Assembles an audit deliverable (kind "report") plus the structured report.
    pub fn audit(report: AuditReport, provider: &str) -> AgentWork {
        let content = report.to_markdown();
        let evidence = json!({ "findings": report.findings.clone(), "contractName": report.contract_name.clone() });
        AgentWork {
            deliverable: Deliverable {
                task_id: 0,
                kind: "report".to_string(),
                title: format!("Invariant audit — {}", report.contract_name),
                content: content.clone(),
                language: Some("markdown".to_string()),
                deliverable_hash: keccak_hex(&content),
                evidence_hash: keccak_hex(&evidence.to_string()),
                attempt: 1,
            },
            findings: report.findings.clone(),
            invariant_test: Some(report.invariant_test),
            patched_source: None,
            patch_diff: None,
            research_report: None,
            landing_page: None,
            provider: provider.to_string(),
        }
    }

    /// Assembles a research deliverable (kind "report") plus the structured report.
    pub fn research(report: ResearchReport, provider: &str) -> AgentWork {
        let content = report.to_markdown();
        let evidence =
            json!({ "competitors": report.competitors.clone(), "topic": report.topic.clone() });
        AgentWork {
            deliverable: Deliverable {
                task_id: 0,
                kind: "report".to_string(),
                title: format!("Market research — {}", report.topic),
                content: content.clone(),
                language: Some("markdown".to_string()),
                deliverable_hash: keccak_hex(&content),
                evidence_hash: keccak_hex(&evidence.to_string()),
                attempt: 1,
            },
            findings: Vec::new(),
            invariant_test: None,
            patched_source: None,
            patch_diff: None,
            research_report: Some(report),
            landing_page: None,
            provider: provider.to_string(),
        }
    }

    /// Assembles a patch deliverable (kind "patch", content = diff).
    pub fn patch(
        contract_name: &str,
        patched_source: String,
        patch_diff: String,
        provider: &str,
    ) -> AgentWork {
        let content = patch_diff.clone();
        let evidence =
            json!({ "patchedSource": patched_source.clone(), "contractName": contract_name });
        AgentWork {
            deliverable: Deliverable {
                task_id: 0,
                kind: "patch".to_string(),
                title: format!("Remediation patch — {contract_name}"),
                content: content.clone(),
                language: Some("diff".to_string()),
                deliverable_hash: keccak_hex(&content),
                evidence_hash: keccak_hex(&evidence.to_string()),
                attempt: 1,
            },
            findings: Vec::new(),
            invariant_test: None,
            patched_source: Some(patched_source),
            patch_diff: Some(patch_diff),
            research_report: None,
            landing_page: None,
            provider: provider.to_string(),
        }
    }

    /// Assembles an artifact deliverable (kind "artifact") for a landing page.
    pub fn landing(page: LandingPage, provider: &str) -> AgentWork {
        let content = page.html.clone();
        let evidence = json!({ "company": page.company, "title": page.tagline });
        AgentWork {
            deliverable: Deliverable {
                task_id: 0,
                kind: "artifact".to_string(),
                title: format!("Landing page — {}", page.company),
                content: content.clone(),
                language: Some("html".to_string()),
                deliverable_hash: keccak_hex(&content),
                evidence_hash: keccak_hex(&evidence.to_string()),
                attempt: 1,
            },
            findings: Vec::new(),
            invariant_test: None,
            patched_source: None,
            patch_diff: None,
            research_report: None,
            landing_page: Some(page),
            provider: provider.to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Auditor / researcher agent
// ---------------------------------------------------------------------------

/// Maps a severity name to the wire enum (accepts common spellings).
fn parse_severity(s: &str) -> Severity {
    match s.trim().to_ascii_lowercase().as_str() {
        "critical" => Severity::Critical,
        "high" => Severity::High,
        "medium" => Severity::Medium,
        "low" => Severity::Low,
        _ => Severity::Info,
    }
}

/// Lowercase severity label, matching the wire format.
fn severity_str(s: Severity) -> &'static str {
    match s {
        Severity::Critical => "critical",
        Severity::High => "high",
        Severity::Medium => "medium",
        Severity::Low => "low",
        Severity::Info => "info",
    }
}

fn finding_ids(findings: &mut [Finding]) {
    for (i, f) in findings.iter_mut().enumerate() {
        if f.id.trim().is_empty() {
            f.id = format!("F-{:02}", i + 1);
        }
    }
}

/// Shape of the JSON the LLM is asked to return for Mode A audits.
#[derive(Debug, Deserialize)]
struct LlmAuditReply {
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    findings: Vec<LlmFinding>,
    #[serde(default, alias = "invariantTest", alias = "invariant_test")]
    invariant_test: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LlmFinding {
    #[serde(default)]
    title: String,
    #[serde(default)]
    severity: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    invariant: String,
}

/// Shape of the JSON the LLM is asked to return for Mode B research.
#[derive(Debug, Deserialize)]
struct LlmResearchReply {
    #[serde(default)]
    overview: String,
    #[serde(default)]
    competitors: Vec<LlmCompetitor>,
    #[serde(default)]
    opportunities: Vec<String>,
    #[serde(default)]
    recommendations: Vec<String>,
    #[serde(default)]
    sources: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct LlmCompetitor {
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    positioning: String,
    #[serde(default)]
    features: Vec<String>,
    #[serde(default)]
    pricing: String,
    #[serde(default)]
    strengths: Vec<String>,
    #[serde(default)]
    weaknesses: Vec<String>,
    #[serde(default)]
    takeaway: String,
}

/// The auditor (Mode A) / researcher (Mode B) specialist.
///
/// Execution is `Ok` even when the LLM is unreachable: any LLM error falls
/// back to the deterministic engine, so demos never crash.
pub struct AuditorResearcherAgent {
    client: LlmClient,
}

impl AuditorResearcherAgent {
    pub fn new(config: &Config) -> Self {
        AuditorResearcherAgent {
            client: LlmClient::from_config(config),
        }
    }

    pub fn with_client(client: LlmClient) -> Self {
        AuditorResearcherAgent { client }
    }

    /// Deterministic researcher: never touches the network.
    pub fn offline() -> Self {
        AuditorResearcherAgent {
            client: LlmClient::offline(),
        }
    }

    pub fn client(&self) -> &LlmClient {
        &self.client
    }

    /// Executes one research/audit task. Never fails because of LLM
    /// availability; only invalid inputs (unknown preset, unparsable budget
    /// upstream) produce an `Err`.
    pub async fn execute(&self, task: &ResearcherTask) -> Result<AgentWork, String> {
        match task {
            ResearcherTask::Audit { target, spec } => {
                let (contract_name, source) = resolve_target(target)?;
                if let Ok(Some(report)) = self.llm_audit(&contract_name, &source, spec).await {
                    return Ok(AgentWork::audit(
                        report,
                        &format!("llm:{}", self.client.describe()),
                    ));
                }
                let report = deterministic_audit(&contract_name, &source);
                Ok(AgentWork::audit(report, "deterministic"))
            }
            ResearcherTask::Research { topic, spec } => {
                if let Ok(Some(report)) = self.llm_research(topic, spec).await {
                    return Ok(AgentWork::research(
                        report,
                        &format!("llm:{}", self.client.describe()),
                    ));
                }
                let report = deterministic_research(topic);
                Ok(AgentWork::research(report, "deterministic"))
            }
        }
    }

    /// LLM-driven audit; `Ok(None)`/`Err` both mean "use the fallback".
    async fn llm_audit(
        &self,
        contract_name: &str,
        source: &str,
        spec: &str,
    ) -> Result<Option<AuditReport>, LlmError> {
        if !self.client.is_configured() {
            return Ok(None);
        }
        let system = "You are the MERCURY auditor specialist. You audit Solidity contracts, \
                      report findings with severities (critical, high, medium, low, info) and \
                      write Foundry invariant tests that prove findings on the EVM. Reply with \
                      JSON only.";
        let user = format!(
            "Task: {spec}\n\nContract name: {contract_name}\n\nSolidity source:\n```solidity\n{source}\n```\n\n\
             Reply with JSON: {{\"summary\": string, \"findings\": [{{\"title\", \"severity\", \
             \"description\", \"invariant\"}}], \"invariantTest\": \"full Solidity test file\"}}."
        );
        let reply: LlmAuditReply = match self.client.chat_json(system, &user).await {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!("llm audit failed, using deterministic fallback: {e}");
                return Ok(None);
            }
        };
        if reply.findings.is_empty() && reply.invariant_test.as_deref().unwrap_or("").is_empty() {
            return Ok(None);
        }
        let mut findings: Vec<Finding> = reply
            .findings
            .into_iter()
            .filter(|f| !f.title.trim().is_empty())
            .map(|f| Finding {
                id: String::new(),
                title: f.title,
                severity: parse_severity(&f.severity),
                description: f.description,
                invariant: f.invariant,
                proven: false,
                remediated: false,
            })
            .collect();
        finding_ids(&mut findings);
        let summary = reply.summary.unwrap_or_else(|| {
            format!(
                "Audit of {contract_name} completed with {} finding(s).",
                findings.len()
            )
        });
        let invariant_test = reply
            .invariant_test
            .unwrap_or_else(|| invariant_test_scaffold(contract_name, source, &findings));
        Ok(Some(AuditReport {
            contract_name: contract_name.to_string(),
            summary,
            findings,
            invariant_test,
        }))
    }

    /// LLM-driven market research; `Ok(None)`/`Err` both mean "use the fallback".
    async fn llm_research(
        &self,
        topic: &str,
        spec: &str,
    ) -> Result<Option<ResearchReport>, LlmError> {
        if !self.client.is_configured() {
            return Ok(None);
        }
        let system = "You are the MERCURY researcher specialist. You produce competitor market \
                      research reports. Reply with JSON only.";
        let user = format!(
            "Task: {spec}\n\nTopic: {topic}\n\n\
             Reply with JSON: {{\"overview\": string, \"competitors\": [{{\"name\", \"url\", \
             \"positioning\", \"features\": [string], \"pricing\", \"strengths\": [string], \
             \"weaknesses\": [string], \"takeaway\"}}], \"opportunities\": [string], \
             \"recommendations\": [string], \"sources\": [string]}}. Include exactly three \
             competitors."
        );
        let reply: LlmResearchReply = match self.client.chat_json(system, &user).await {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!("llm research failed, using deterministic fallback: {e}");
                return Ok(None);
            }
        };
        if reply.competitors.is_empty() {
            return Ok(None);
        }
        Ok(Some(ResearchReport {
            topic: topic.to_string(),
            overview: if reply.overview.trim().is_empty() {
                format!("Market landscape for \"{topic}\".")
            } else {
                reply.overview
            },
            competitors: reply
                .competitors
                .into_iter()
                .filter(|c| !c.name.trim().is_empty())
                .map(|c| Competitor {
                    name: c.name,
                    url: c.url,
                    positioning: c.positioning,
                    features: c.features,
                    pricing: c.pricing,
                    strengths: c.strengths,
                    weaknesses: c.weaknesses,
                    takeaway: c.takeaway,
                })
                .collect(),
            opportunities: reply.opportunities,
            recommendations: reply.recommendations,
            sources: reply.sources,
            generated_by: format!("llm:{}", self.client.describe()),
        }))
    }
}

/// Resolves a task target to (contract name, source).
fn resolve_target(target: &AuditTarget) -> Result<(String, String), String> {
    match target {
        AuditTarget::Preset { id } => match id.as_str() {
            "access-control-vault" => Ok((
                "AccessControlVault".to_string(),
                DEMO_AUDIT_TARGETS_SOURCE.to_string(),
            )),
            "accounting-pool" => Ok((
                "AccountingPool".to_string(),
                DEMO_AUDIT_TARGETS_SOURCE.to_string(),
            )),
            "treasury-vault" => Ok((
                "TreasuryVault".to_string(),
                TREASURY_VAULT_SOURCE.to_string(),
            )),
            other => Err(format!("unknown audit preset: {other}")),
        },
        AuditTarget::Source {
            contract_name,
            source,
        } => Ok((contract_name.clone(), source.clone())),
    }
}

// ---------------------------------------------------------------------------
// Deterministic audit engine
// ---------------------------------------------------------------------------

/// Deterministic audit: presets use their documented known issues and
/// hand-written invariant tests; custom sources go through a heuristic
/// rule scanner and receive an invariant test scaffold. Public so callers
/// can force deterministic mode explicitly.
pub fn deterministic_audit(contract_name: &str, source: &str) -> AuditReport {
    if contract_name == "AccessControlVault" && source.contains("contract AccessControlVault") {
        return access_control_vault_audit();
    }
    if contract_name == "AccountingPool" && source.contains("contract AccountingPool") {
        return accounting_pool_audit();
    }
    if contract_name == "TreasuryVault" && source.contains("contract TreasuryVault") {
        return treasury_vault_audit();
    }
    scanner_audit(contract_name, source)
}

/// Known benchmark issue: missing access control (CONTEXT.md §4.3).
fn access_control_vault_audit() -> AuditReport {
    let findings = vec![Finding {
        id: "F-01".to_string(),
        title: "Missing access control on setTreasury and sweep".to_string(),
        severity: Severity::Critical,
        description: "`setTreasury` and `sweep` have no caller check: any account can \
                      redirect the treasury to itself and drain the full vault balance. \
                      `pause()` performs the `msg.sender != owner` check but the two \
                      state-changing entry points omit it."
            .to_string(),
        invariant: "Only the owner can change the treasury or move funds".to_string(),
        proven: false,
        remediated: false,
    }];
    let invariant_test = access_control_vault_invariant_test("AccessControlVault");
    AuditReport {
        contract_name: "AccessControlVault".to_string(),
        summary: "The vault exposes two unrestricted entry points that let any caller \
                  take over the treasury and sweep all funds. The invariant test below \
                  proves the break by simulating non-owner calls."
            .to_string(),
        findings,
        invariant_test,
    }
}

/// Known benchmark issue: bonus payout never debited (CONTEXT.md §4.3).
fn accounting_pool_audit() -> AuditReport {
    let findings = vec![Finding {
        id: "F-01".to_string(),
        title: "Withdrawal bonus is paid but never debited".to_string(),
        severity: Severity::High,
        description: "`withdraw(amount)` pays out `amount + 25% bonus` but debits only \
                      `amount` from the caller's recorded balance and from `totalAccounted`. \
                      Repeated withdrawals therefore pay out more than was deposited, \
                      draining other depositors' funds and breaking pool solvency."
            .to_string(),
        invariant: "The sum of recorded balances never exceeds the pool balance, and every \
                    payout is fully debited"
            .to_string(),
        proven: false,
        remediated: false,
    }];
    let invariant_test = accounting_pool_invariant_test("AccountingPool");
    AuditReport {
        contract_name: "AccountingPool".to_string(),
        summary: "The pool pays a 25% withdrawal bonus without debiting it, so the recorded \
                  balances drift above the real balance. The invariant test proves the \
                  solvency break on the EVM."
            .to_string(),
        findings,
        invariant_test,
    }
}

/// Known benchmark issue: withdraw has no owner check (flagship target #3).
fn treasury_vault_audit() -> AuditReport {
    let findings = vec![Finding {
        id: "F-01".to_string(),
        title: "Missing access control on withdraw".to_string(),
        severity: Severity::Critical,
        description: "`withdraw(to, amount)` has no caller check: any account can \
                      withdraw any amount to any recipient and drain the full vault \
                      balance. `pause()` and `transferOwnership()` perform the \
                      `msg.sender != owner` check but the withdrawal entry point omits it."
            .to_string(),
        invariant: "Only the owner can move funds out of the vault".to_string(),
        proven: false,
        remediated: false,
    }];
    let invariant_test = treasury_vault_invariant_test("TreasuryVault");
    AuditReport {
        contract_name: "TreasuryVault".to_string(),
        summary: "The vault lets any caller move funds out with withdraw(), so the \
                  balance is unprotected. The invariant test proves the break by \
                  simulating non-owner withdrawals on the EVM."
            .to_string(),
        findings,
        invariant_test,
    }
}

/// Foundry invariant test template for AccessControlVault. Placeholders:
/// `__TARGET__` (contract name) and `__FILE__` (source file stem).
const ACCESS_CONTROL_INVARIANT_TEST: &str = r##"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test} from "forge-std/Test.sol";
import {__TARGET__} from "../src/__FILE__.sol";

/// Foundry invariant test: only the owner may change the treasury or sweep
/// the vault balance. The invariant functions simulate non-owner calls, so
/// the test fails deterministically against the unpatched contract and
/// passes once the patch enforces the owner check.
/// Run with: forge test --match-contract __TARGET__Invariant -vv
contract __TARGET__Invariant is Test {
    __TARGET__ public target;

    address public constant OWNER = address(0x1);
    address public constant ATTACKER = address(0xdead);

    function setUp() public {
        // Deploy from a fixed EOA so the test contract itself is NOT the
        // owner: every call made by this test (and by the invariant
        // runner's fuzzed sequences) is a non-owner call.
        vm.prank(OWNER);
        target = new __TARGET__();
    }

    /// Keeps the invariant runner active between checks (harmless call).
    function targetDeposit() public {
        target.deposit();
    }

    /// Invariant: only the owner can change the treasury.
    function invariant_onlyOwnerSetsTreasury() public {
        address ownerBefore = target.owner();
        try target.setTreasury(ATTACKER) {
            // The call succeeded from a non-owner: the treasury must not move.
            assertEq(target.treasury(), ownerBefore, "non-owner changed the treasury");
        } catch {
            // A revert is acceptable; the treasury must be unchanged either way.
            assertEq(target.treasury(), ownerBefore, "treasury changed during reverted call");
        }
    }

    /// Invariant: only the owner can sweep the vault balance.
    function invariant_onlyOwnerSweeps() public {
        vm.deal(address(target), 1 ether);
        address treasuryBefore = target.treasury();
        uint256 balanceBefore = address(target).balance;
        try target.sweep() {
            assertEq(address(target).balance, balanceBefore, "non-owner swept vault funds");
        } catch {
            assertEq(address(target).balance, balanceBefore, "balance changed during reverted call");
        }
        assertEq(target.treasury(), treasuryBefore, "treasury changed");
    }
}
"##;

/// Foundry invariant test template for AccountingPool.
const ACCOUNTING_POOL_INVARIANT_TEST: &str = r##"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test} from "forge-std/Test.sol";
import {__TARGET__} from "../src/__FILE__.sol";

/// Foundry invariant test: every withdrawal payout must be fully debited
/// from the caller's recorded balance and the pool must never become
/// insolvent. Fails deterministically against the unpatched contract
/// (the 25% bonus is paid but not debited) and passes after the patch.
/// Run with: forge test --match-contract __TARGET__Invariant -vv
contract __TARGET__Invariant is Test {
    __TARGET__ public target;
    User public user;

    function setUp() public {
        // Deploy from a fixed EOA so the test contract itself is NOT the
        // owner: fuzzed pause() calls from the test contract / runner are
        // then rejected instead of pausing the pool.
        vm.prank(address(0x1));
        target = new __TARGET__();
        user = new User(target);
        // Keep the fuzzer away from the helper: a fuzzed payable deposit on
        // the User contract would let the runner cycle pool funds back into
        // the pool and create phantom accounting.
        excludeContract(address(user));
        // One-time bonus liquidity for the pool (e.g. funds of earlier
        // depositors), so the withdrawal bonus can actually be paid out.
        vm.deal(address(target), 5 ether);
    }

    /// Keeps the invariant runner active between checks (harmless call).
    function targetDeposit() public {
        target.deposit();
    }

    /// Invariant: the amount paid out by withdraw() is fully debited from
    /// the caller's recorded balance, and the pool stays solvent.
    function invariant_withdrawPayoutFullyDebited() public {
        // Refund both the depositor and this test contract each execution:
        // fuzzed deposits can drain the test contract's balance between
        // checks, so it must re-fund itself before sending value.
        vm.deal(address(this), 10 ether);
        vm.deal(address(user), 10 ether);
        user.deposit{value: 2 ether}();

        uint256 creditedBefore = target.balances(address(user));
        uint256 poolBefore = address(target).balance;

        user.withdraw(1 ether);

        uint256 paid = poolBefore - address(target).balance;
        uint256 debited = creditedBefore - target.balances(address(user));
        assertGe(debited, paid, "withdrawal payout was not fully debited");
        // Per-depositor solvency: the pool balance must cover the user's
        // recorded balance. (A pool-wide check is skipped because the
        // invariant runner may self-call the pool with its own funds,
        // which creates phantom accounting that is a harness artifact.)
        assertGe(
            address(target).balance,
            target.balances(address(user)),
            "pool cannot cover the depositor's recorded balance"
        );
    }
}

/// A plain depositor whose receive() accepts payout ETH (the test contract
/// itself rejects unexpected ETH transfers, so payouts must not go to it).
contract User {
    __TARGET__ public pool;

    constructor(__TARGET__ pool_) {
        pool = pool_;
    }

    function deposit() external payable {
        pool.deposit{value: msg.value}();
    }

    function withdraw(uint256 amount) external {
        pool.withdraw(amount);
    }

    receive() external payable {}
}
"##;

/// Foundry invariant test template for TreasuryVault. Placeholders:
/// `__TARGET__` (contract name) and `__FILE__` (source file stem).
const TREASURY_INVARIANT_TEST: &str = r##"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test} from "forge-std/Test.sol";
import {__TARGET__} from "../src/__FILE__.sol";

/// Foundry invariant test: only the owner may move funds out of the vault.
/// The invariant functions simulate non-owner withdrawals, so the test fails
/// deterministically against the unpatched contract and passes once the patch
/// enforces the owner check.
/// Run with: forge test --match-contract __TARGET__Invariant -vv
contract __TARGET__Invariant is Test {
    __TARGET__ public target;

    address public constant OWNER = address(0x1);
    address public constant ATTACKER = address(0xdead);

    function setUp() public {
        // Deploy from a fixed EOA so the test contract itself is NOT the
        // owner: every call made by this test (and by the invariant
        // runner's fuzzed sequences) is a non-owner call.
        vm.prank(OWNER);
        target = new __TARGET__();
        vm.deal(OWNER, 10 ether);
    }

    /// Keeps the invariant runner active between checks (harmless call).
    function targetDeposit() public {
        target.deposit();
    }

    /// Invariant: a non-owner withdraw must not move funds out of the vault.
    function invariant_onlyOwnerWithdraws() public {
        vm.deal(address(target), 1 ether);
        uint256 balanceBefore = address(target).balance;
        try target.withdraw(ATTACKER, balanceBefore) {
            assertEq(address(target).balance, balanceBefore, "non-owner drained the vault");
        } catch {
            assertEq(address(target).balance, balanceBefore, "balance changed during reverted call");
        }
    }

    /// Invariant: the owner can always withdraw the full balance.
    function invariant_ownerCanWithdraw() public {
        vm.deal(address(target), 1 ether);
        uint256 balanceBefore = address(target).balance;
        vm.prank(OWNER);
        target.withdraw(ATTACKER, balanceBefore);
        assertEq(address(target).balance, 0, "owner withdrawal failed");
    }
}
"##;

fn access_control_vault_invariant_test(contract_name: &str) -> String {
    // Preset sources ship in one file named after the target contract.
    let file = contract_name;
    ACCESS_CONTROL_INVARIANT_TEST
        .replace("__TARGET__", contract_name)
        .replace("__FILE__", file)
}

fn accounting_pool_invariant_test(contract_name: &str) -> String {
    let file = contract_name;
    ACCOUNTING_POOL_INVARIANT_TEST
        .replace("__TARGET__", contract_name)
        .replace("__FILE__", file)
}

fn treasury_vault_invariant_test(contract_name: &str) -> String {
    let file = contract_name;
    TREASURY_INVARIANT_TEST
        .replace("__TARGET__", contract_name)
        .replace("__FILE__", file)
}

// --- heuristic rule scanner for pasted sources ------------------------------

/// One extracted Solidity function.
struct FunctionInfo {
    name: String,
    /// Signature up to and including the opening brace.
    signature: String,
    body: String,
    /// Byte range of the whole function in the source (end exclusive).
    start: usize,
    end: usize,
}

/// Advances a byte index to the next char boundary (UTF-8 safe).
fn next_char_boundary(source: &str, i: usize) -> usize {
    source[i..]
        .chars()
        .next()
        .map(|c| i + c.len_utf8())
        .unwrap_or(i + 1)
}

/// Extracts top-level functions with a naive brace matcher (string literals
/// handled by a quote toggle; good enough for demo contracts).
fn extract_functions(source: &str) -> Vec<FunctionInfo> {
    let mut out = Vec::new();
    let mut i = 0;
    let needle = "function ";
    while i + needle.len() <= source.len() {
        if &source[i..i + needle.len()] != needle {
            i = next_char_boundary(source, i);
            continue;
        }
        // Word boundary before "function".
        let prev_ok = i == 0 || {
            let c = source[..i].chars().next_back().unwrap_or(' ');
            !(c.is_alphanumeric() || c == '_')
        };
        if !prev_ok {
            i = next_char_boundary(source, i);
            continue;
        }
        // Function name: identifier between "function " and "(".
        let sig_start = i;
        let name_start = i + needle.len();
        let name_end = match source[name_start..].find('(') {
            Some(off) => name_start + off,
            None => {
                i = next_char_boundary(source, i);
                continue;
            }
        };
        let name = source[name_start..name_end].trim().to_string();
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            i = next_char_boundary(source, i);
            continue;
        }
        // Opening brace after the closing paren of the signature. A ';' at
        // paren depth 0 marks a bodyless declaration (interface / abstract)
        // and aborts the search.
        let after_name = name_end;
        let mut parens = 0usize;
        let mut in_str = false;
        let mut open_brace = None;
        for (j, c) in source[after_name..].char_indices() {
            match c {
                '"' => in_str = !in_str,
                '(' if !in_str => parens += 1,
                ')' if !in_str => {
                    parens = parens.saturating_sub(1);
                }
                '{' if !in_str && parens == 0 => {
                    open_brace = Some(after_name + j);
                    break;
                }
                ';' if !in_str && parens == 0 => break,
                _ => {}
            }
        }
        let Some(ob) = open_brace else {
            i = next_char_boundary(source, i);
            continue;
        };
        // Match braces to the end of the body.
        let mut depth = 0usize;
        let mut in_str = false;
        let mut end = None;
        for (j, c) in source[ob..].char_indices() {
            match c {
                '"' => in_str = !in_str,
                '{' if !in_str => depth += 1,
                '}' if !in_str => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(ob + j + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(e) = end else {
            i = next_char_boundary(source, i);
            continue;
        };
        out.push(FunctionInfo {
            name,
            signature: source[sig_start..ob + 1].to_string(),
            body: source[ob + 1..e - 1].to_string(),
            start: sig_start,
            end: e,
        });
        i = e;
    }
    out
}

/// Collects declared state-variable names with a pragmatic line heuristic
/// (`<type> [public] <name>` / `mapping(...) [public] <name>` / `<name> =`).
/// Lines inside function bodies are skipped using the extracted byte ranges.
fn extract_state_vars(source: &str, functions: &[FunctionInfo]) -> Vec<String> {
    let in_function = |byte: usize| functions.iter().any(|f| byte >= f.start && byte < f.end);
    let mut names = Vec::new();
    let mut byte = 0usize;
    for line in source.lines() {
        // Ignore trailing comments for line-shape matching.
        let stripped = line.split("//").next().unwrap_or(line);
        let t = stripped.trim();
        let is_decl = t.ends_with(';')
            && (t.starts_with("address")
                || t.starts_with("uint")
                || t.starts_with("int")
                || t.starts_with("bool")
                || t.starts_with("bytes")
                || t.starts_with("string")
                || t.starts_with("mapping"));
        if is_decl && !in_function(byte) {
            // Name = last identifier token before ';', skipping initializers.
            let clean = t.trim_end_matches(';').trim();
            let tokens: Vec<&str> = clean.split_whitespace().collect();
            let candidate = if clean.contains('=') {
                tokens.iter().rev().find(|tok| {
                    **tok != "=" && !tok.starts_with("0x") && !tok.chars().all(|c| c.is_numeric())
                })
            } else {
                tokens.last()
            };
            if let Some(c) = candidate {
                let name: String = c
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect();
                if !name.is_empty()
                    && !name.eq_ignore_ascii_case("public")
                    && !name.eq_ignore_ascii_case("constant")
                {
                    names.push(name);
                }
            }
        }
        byte += line.len() + 1;
    }
    names.sort();
    names.dedup();
    names
}

/// Heuristic rule-based scan of a pasted contract. Deterministic: identical
/// input always yields identical findings.
fn scanner_audit(contract_name: &str, source: &str) -> AuditReport {
    let functions = extract_functions(source);
    let state_vars = extract_state_vars(source, &functions);
    let has_owner = state_vars.iter().any(|v| v == "owner");

    let mut findings: Vec<Finding> = Vec::new();
    for f in &functions {
        let lower_sig = f.signature.to_ascii_lowercase();
        let is_view = lower_sig.contains("view") || lower_sig.contains("pure");
        let is_external = lower_sig.contains("external") || lower_sig.contains("public");
        if is_view || !is_external {
            continue;
        }
        let guarded = f.body.contains("msg.sender == owner")
            || f.body.contains("msg.sender != owner")
            || f.body.contains("onlyOwner");
        let writes_state = state_vars.iter().any(|v| {
            f.body.contains(&format!("{v} ="))
                || f.body.contains(&format!("{v}+="))
                || f.body.contains(&format!("{v}-="))
        });
        let calls_out =
            f.body.contains(".call{") || f.body.contains(".transfer(") || f.body.contains(".send(");
        let checks_result = f.body.contains("if (!ok)") || f.body.contains("require(success");

        if (writes_state || calls_out) && !guarded {
            findings.push(Finding {
                id: String::new(),
                title: format!(
                    "State-changing function `{}` lacks explicit access control",
                    f.name
                ),
                severity: Severity::Medium,
                description: format!(
                    "`{}` mutates contract state or moves funds without an explicit caller \
                     check. Verify whether the function is intended to be permissionless; \
                     if it must be restricted{} add an owner check.",
                    f.name,
                    if has_owner {
                        ""
                    } else {
                        " (note: no `owner` variable is declared),"
                    }
                ),
                invariant: if has_owner {
                    format!("Only the owner may call `{}`", f.name)
                } else {
                    format!("Unauthorized callers cannot change state via `{}`", f.name)
                },
                proven: false,
                remediated: false,
            });
        }
        if f.body.contains(".call{") && !checks_result {
            findings.push(Finding {
                id: String::new(),
                title: format!("Unchecked low-level call in `{}`", f.name),
                severity: Severity::High,
                description: format!(
                    "`{}` performs a low-level `.call` whose success flag is never checked. \
                     A failed transfer silently succeeds at the caller level, which can lock \
                     funds or corrupt accounting.",
                    f.name
                ),
                invariant: "Every low-level call result is checked and reverts on failure"
                    .to_string(),
                proven: false,
                remediated: false,
            });
        }
        if f.body.contains("tx.origin") {
            findings.push(Finding {
                id: String::new(),
                title: format!("`tx.origin` used for authorization in `{}`", f.name),
                severity: Severity::High,
                description: format!(
                    "`{}` relies on `tx.origin`, which is vulnerable to phishing via \
                     intermediate contracts. Use `msg.sender` instead.",
                    f.name
                ),
                invariant: "Authorization never depends on `tx.origin`".to_string(),
                proven: false,
                remediated: false,
            });
        }
        if f.body.contains(".call{") {
            let call_pos = f.body.find(".call{").unwrap_or(0);
            let tail = &f.body[call_pos..];
            let updates_after = tail.contains("-=") || tail.contains("+=");
            if updates_after {
                findings.push(Finding {
                    id: String::new(),
                    title: format!(
                        "State updated after external call in `{}` (reentrancy window)",
                        f.name
                    ),
                    severity: Severity::Medium,
                    description: format!(
                        "`{}` updates accounting after the external call returns, leaving a \
                         reentrancy window. Apply checks-effects-interactions ordering or a \
                         reentrancy guard.",
                        f.name
                    ),
                    invariant: "Accounting is always consistent before external calls".to_string(),
                    proven: false,
                    remediated: false,
                });
            }
        }
    }
    finding_ids(&mut findings);

    let invariant_test = invariant_test_scaffold(contract_name, source, &findings);
    let summary = match findings.len() {
        0 => format!(
            "Heuristic scan of {contract_name} found no issues matching the rule set. \
             This is a deterministic fallback review, not a substitute for a full audit."
        ),
        n => format!(
            "Heuristic scan of {contract_name} found {n} issue(s). Findings are rule-based \
             (deterministic fallback review) and should be confirmed by a manual read."
        ),
    };
    AuditReport {
        contract_name: contract_name.to_string(),
        summary,
        findings,
        invariant_test,
    }
}

/// Invariant test scaffold for scanned contracts: generates an executable
/// try/catch invariant per parameterless function flagged for missing
/// access control, plus precise TODO notes for parameterized functions
/// (which need a handler with fuzzed arguments to compile).
fn invariant_test_scaffold(contract_name: &str, source: &str, findings: &[Finding]) -> String {
    let functions = extract_functions(source);
    let mut invariants = String::new();
    for f in findings {
        let Some(fn_name) =
            backticked_name(&f.description).or_else(|| backticked_name(&f.invariant))
        else {
            continue;
        };
        let Some(func) = functions.iter().find(|x| x.name == fn_name) else {
            continue;
        };
        let lower_sig = func.signature.to_ascii_lowercase();
        if !lower_sig.contains("external") && !lower_sig.contains("public") {
            continue;
        }
        // Parameters = anything between the last "(" and the closing ")"
        // of the signature (the signature ends with the opening brace).
        let sig = func.signature.trim_end_matches('{').trim_end();
        let has_params = match sig.rfind('(') {
            Some(open) => !sig[open + 1..]
                .trim()
                .trim_end_matches(')')
                .trim()
                .is_empty(),
            None => true,
        };
        if has_params {
            invariants.push_str(&format!(
                "    // TODO: cover `{}` with a handler that fuzzes its arguments and\n    // asserts the invariant below (the function takes parameters).\n    // Invariant: {}\n\n",
                fn_name, f.invariant
            ));
            continue;
        }
        invariants.push_str(&format!(
            "    /// Invariant: {inv}\n    function invariant_{safe}() public {{\n        address ownerBefore = target.owner();\n        try target.{fn}() {{\n            assertEq(target.owner(), ownerBefore, \"non-owner changed owner-controlled state\");\n        }} catch {{\n            assertEq(target.owner(), ownerBefore, \"state changed during reverted call\");\n        }}\n    }}\n\n",
            inv = f.invariant,
            safe = sanitize_ident(&fn_name),
            fn = fn_name
        ));
    }
    INVARIANT_SCAFFOLD_TEMPLATE
        .replace("__TARGET__", contract_name)
        .replace("__FILE__", contract_name)
        .replace("__INVARIANTS__", invariants.trim_end())
}

const INVARIANT_SCAFFOLD_TEMPLATE: &str = r##"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {Test} from "forge-std/Test.sol";
import {__TARGET__} from "../src/__FILE__.sol";

/// Foundry invariant test scaffold generated from the deterministic rule
/// scan. Each invariant function simulates a non-owner call and asserts the
/// owner-controlled state did not move. Tighten the assertions per finding
/// before relying on this test.
/// Run with: forge test --match-contract __TARGET__Invariant -vv
contract __TARGET__Invariant is Test {
    __TARGET__ public target;

    address public constant OWNER = address(0x1);
    address public constant ATTACKER = address(0xdead);

    function setUp() public {
        // Deploy from a fixed EOA so the test contract itself is NOT the
        // owner: every call made by this test (and by the invariant
        // runner's fuzzed sequences) is a non-owner call.
        vm.prank(OWNER);
        target = new __TARGET__();
    }

__INVARIANTS__
}
"##;

fn backticked_name(text: &str) -> Option<String> {
    let start = text.find('`')?;
    let rest = &text[start + 1..];
    let end = rest.find('`')?;
    let name = &rest[..end];
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    Some(name.to_string())
}

fn sanitize_ident(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Deterministic market research engine
// ---------------------------------------------------------------------------

/// Deterministic competitor catalog: keyword lookup over curated entries.
/// Unknown topics get clearly-labelled template profiles, so demos always
/// produce a complete report without network access.
fn deterministic_research(topic: &str) -> ResearchReport {
    let lower = topic.to_ascii_lowercase();
    let competitors: Vec<Competitor> = if lower.contains("landing")
        || lower.contains("web")
        || lower.contains("page")
        || lower.contains("builder")
    {
        landing_page_competitors()
    } else if lower.contains("audit") || lower.contains("security") || lower.contains("contract") {
        security_competitors()
    } else if lower.contains("ai") || lower.contains("agent") || lower.contains("startup") {
        ai_competitors()
    } else {
        generic_competitors(topic)
    };

    let overview = format!(
        "The market around \"{topic}\" splits into design-led builders, conversion \
         tooling and general-purpose platforms. Buyers value speed to a polished, \
         production-ready result; the main differentiation is depth of control versus \
         ease of use. This report is generated by the deterministic research engine \
         (no live LLM call); verify the profiles before production use."
    );

    ResearchReport {
        topic: topic.to_string(),
        overview,
        opportunities: vec![
            format!(
                "Position for \"{topic}\" with a single-file, deploy-anywhere artifact \
                 that works offline."
            ),
            "Automate the research-to-build loop so a brief becomes a live page in minutes."
                .to_string(),
            "Offer transparent, verifiable delivery (hashed evidence) as a differentiator."
                .to_string(),
            "Bundle conversion analytics without third-party trackers.".to_string(),
        ],
        recommendations: vec![
            "Lead with a bold value proposition and one primary call to action.".to_string(),
            "Ship the page as static HTML/CSS with no external dependencies.".to_string(),
            "A/B test the hero headline first; it drives most of the conversion lift.".to_string(),
            "Publish the competitor comparison as social proof on the page.".to_string(),
        ],
        sources: competitors
            .iter()
            .map(|c| format!("{} — public product pages and documentation", c.url))
            .collect(),
        competitors,
        generated_by: "deterministic".to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn competitor(
    name: &str,
    url: &str,
    positioning: &str,
    features: &[&str],
    pricing: &str,
    strengths: &[&str],
    weaknesses: &[&str],
    takeaway: &str,
) -> Competitor {
    Competitor {
        name: name.to_string(),
        url: url.to_string(),
        positioning: positioning.to_string(),
        features: features.iter().map(|s| s.to_string()).collect(),
        pricing: pricing.to_string(),
        strengths: strengths.iter().map(|s| s.to_string()).collect(),
        weaknesses: weaknesses.iter().map(|s| s.to_string()).collect(),
        takeaway: takeaway.to_string(),
    }
}

fn landing_page_competitors() -> Vec<Competitor> {
    vec![
        competitor(
            "Framer",
            "https://www.framer.com",
            "Design-led site builder with AI generation from a prompt.",
            &[
                "Drag-and-drop canvas with motion design",
                "AI page generation from a text prompt",
                "Built-in CMS collections",
                "Per-locale pricing and instant publish",
            ],
            "Free tier; paid site plans from about $5/site/month.",
            &[
                "Fastest path from idea to polished page",
                "Strong animation and interactions",
            ],
            &[
                "Weak e-commerce support",
                "Platform lock-in",
                "Limited backend logic",
            ],
            "Ship a polished AI startup landing page in hours, not weeks.",
        ),
        competitor(
            "Webflow",
            "https://webflow.com",
            "Professional visual web development platform with CMS and enterprise hosting.",
            &[
                "Visual CSS and responsive control",
                "CMS collections and dynamic pages",
                "E-commerce and Logic automation",
                "Enterprise-grade hosting and SEO",
            ],
            "Free starter; site plans from about $14/month.",
            &[
                "Design fidelity and code export",
                "Strong SEO and performance tooling",
            ],
            &["Steep learning curve", "Expensive for simple pages"],
            "Production-grade control when the page must grow beyond a landing page.",
        ),
        competitor(
            "Unbounce",
            "https://unbounce.com",
            "AI-powered landing page optimization and conversion testing.",
            &[
                "AI copywriting and Smart Builder",
                "Smart Traffic automatic A/B routing",
                "Popups and sticky bars",
                "Deep integrations with CRMs and analytics",
            ],
            "Plans from about $99/month.",
            &[
                "Conversion-first feature set",
                "Strong testing and analytics",
            ],
            &["Less flexible visual design", "Higher entry price"],
            "Optimization and testing matter as much as the initial design.",
        ),
    ]
}

fn security_competitors() -> Vec<Competitor> {
    vec![
        competitor(
            "Trail of Bits",
            "https://www.trailofbits.com",
            "Boutique security research firm with deep tooling.",
            &[
                "Smart-contract and protocol audits",
                "Fuzzing and symbolic execution tooling",
                "Security engineering retainers",
            ],
            "Engagement-based pricing.",
            &["Strong research pedigree", "First-class tooling"],
            &["Premium pricing", "Longer lead times"],
            "Invest in tooling-backed evidence, not just written reports.",
        ),
        competitor(
            "Quantstamp",
            "https://quantstamp.com",
            "Audit platform with insurance products.",
            &[
                "Automated scanning plus manual review",
                "DeFi-focused audit service",
                "Post-audit insurance coverage",
            ],
            "Engagement-based pricing.",
            &["Insurance offering", "DeFi specialization"],
            &["Less depth on novel ecosystems"],
            "Pair findings with financial assurances where possible.",
        ),
        competitor(
            "OpenZeppelin",
            "https://www.openzeppelin.com",
            "Standards and security ecosystem, from libraries to audits.",
            &[
                "Battle-tested contract libraries",
                "Upgradeable contracts and Defender tooling",
                "Professional audit services",
            ],
            "Library is open source; audits engagement-based.",
            &["Industry-standard libraries", "Ecosystem trust"],
            &["Library-first framing can overshadow bespoke needs"],
            "Build on standards so the surface under review is smaller.",
        ),
    ]
}

fn ai_competitors() -> Vec<Competitor> {
    vec![
        competitor(
            "Framer",
            "https://www.framer.com",
            "AI site generation for non-developers.",
            &["Prompt-to-page generation", "Template marketplace"],
            "Free tier; paid plans from about $5/site/month.",
            &["Instant results", "Low barrier to entry"],
            &["Generic output without tuning", "Lock-in"],
            "Speed wins the first version; differentiation wins the market.",
        ),
        competitor(
            "Wix Studio",
            "https://www.wix.com/studio",
            "AI-assisted agency-grade builder.",
            &[
                "AI design assistant",
                "Full business tooling",
                "Managed hosting",
            ],
            "From about $16/month.",
            &["All-in-one ecosystem", "Business integrations"],
            &["Heavier pages", "Template feel"],
            "Own the full customer journey, not just the landing page.",
        ),
        competitor(
            "Carrd",
            "https://carrd.co",
            "Simple, cheap single-page sites.",
            &["Single-page focus", "One-time pricing"],
            "Free tier; Pro about $19/year.",
            &["Cheap and simple", "Fast"],
            &["Minimal customization", "No real CMS"],
            "A great landing page does not need a big platform to ship.",
        ),
    ]
}

fn generic_competitors(topic: &str) -> Vec<Competitor> {
    let slug = title_case_topic(topic);
    vec![
        competitor(
            &format!("{slug} One"),
            "https://example.com",
            "Template competitor profile (deterministic fallback research).",
            &["Representative feature A", "Representative feature B"],
            "Unknown",
            &["Placeholder strength"],
            &["Placeholder weakness"],
            "Verify against real market data before relying on this profile.",
        ),
        competitor(
            &format!("{slug} Plus"),
            "https://example.com",
            "Template competitor profile (deterministic fallback research).",
            &["Representative feature C", "Representative feature D"],
            "Unknown",
            &["Placeholder strength"],
            &["Placeholder weakness"],
            "Verify against real market data before relying on this profile.",
        ),
        competitor(
            &format!("{slug} Pro"),
            "https://example.com",
            "Template competitor profile (deterministic fallback research).",
            &["Representative feature E", "Representative feature F"],
            "Unknown",
            &["Placeholder strength"],
            &["Placeholder weakness"],
            "Verify against real market data before relying on this profile.",
        ),
    ]
}

/// Title-cases the first two meaningful words of a topic for placeholder
/// naming (deterministic).
fn title_case_topic(topic: &str) -> String {
    let stop = ["the", "a", "an", "for", "of", "and", "to", "with"];
    topic
        .split_whitespace()
        .filter(|w| !stop.contains(&w.to_ascii_lowercase().as_str()))
        .take(2)
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------------
// Developer / patcher agent
// ---------------------------------------------------------------------------

/// Shape of the JSON the LLM is asked to return for Mode A patching.
#[derive(Debug, Deserialize)]
struct LlmPatchReply {
    #[serde(default, alias = "patchedSource", alias = "patched_source")]
    patched_source: String,
}

/// The developer (Mode A patcher) / builder (Mode B) specialist.
pub struct DeveloperPatcherAgent {
    client: LlmClient,
}

impl DeveloperPatcherAgent {
    pub fn new(config: &Config) -> Self {
        DeveloperPatcherAgent {
            client: LlmClient::from_config(config),
        }
    }

    pub fn with_client(client: LlmClient) -> Self {
        DeveloperPatcherAgent { client }
    }

    /// Deterministic patcher: never touches the network.
    pub fn offline() -> Self {
        DeveloperPatcherAgent {
            client: LlmClient::offline(),
        }
    }

    pub fn client(&self) -> &LlmClient {
        &self.client
    }

    /// Executes one patching/building task. LLM failures fall back to the
    /// deterministic engine; only truly invalid inputs produce an `Err`.
    pub async fn execute(&self, task: &DeveloperTask) -> Result<AgentWork, String> {
        match task {
            DeveloperTask::Patch {
                source,
                contract_name,
                findings,
                spec,
            } => {
                if source.trim().is_empty() {
                    return Err("cannot patch an empty contract source".to_string());
                }
                if let Ok(Some(patched)) =
                    self.llm_patch(source, contract_name, findings, spec).await
                {
                    let diff = line_diff(source, &patched);
                    return Ok(AgentWork::patch(
                        contract_name,
                        patched,
                        diff,
                        &format!("llm:{}", self.client.describe()),
                    ));
                }
                let patched = deterministic_patch(contract_name, source, findings);
                let diff = line_diff(source, &patched);
                Ok(AgentWork::patch(
                    contract_name,
                    patched,
                    diff,
                    "deterministic",
                ))
            }
            DeveloperTask::LandingPage {
                topic,
                research_summary,
                spec,
            } => {
                if let Ok(Some(page)) = self.llm_landing(topic, research_summary, spec).await {
                    return Ok(AgentWork::landing(
                        page,
                        &format!("llm:{}", self.client.describe()),
                    ));
                }
                // Deterministic page: rebuild the research too (offline path).
                let report = match serde_json::from_str::<ResearchReport>(research_summary) {
                    Ok(r) => r,
                    Err(_) => deterministic_research(topic),
                };
                Ok(AgentWork::landing(
                    build_landing_page(topic, &report),
                    "deterministic",
                ))
            }
        }
    }

    /// LLM-driven patch; `Ok(None)`/`Err` both mean "use the fallback".
    async fn llm_patch(
        &self,
        source: &str,
        contract_name: &str,
        findings: &[Finding],
        spec: &str,
    ) -> Result<Option<String>, LlmError> {
        if !self.client.is_configured() {
            return Ok(None);
        }
        let findings_json = serde_json::to_string_pretty(findings).unwrap_or_default();
        let system = "You are the MERCURY remediation specialist. You write minimal, surgical \
                      Solidity patches that fix proven findings without changing any other \
                      behaviour. Reply with JSON only.";
        let user = format!(
            "Task: {spec}\n\nContract name: {contract_name}\n\nFindings:\n{findings_json}\n\n\
             Original source:\n```solidity\n{source}\n```\n\n\
             Reply with JSON: {{\"patchedSource\": \"the complete patched contract source\"}}."
        );
        let reply: LlmPatchReply = match self.client.chat_json(system, &user).await {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!("llm patch failed, using deterministic fallback: {e}");
                return Ok(None);
            }
        };
        let patched = reply.patched_source.trim().to_string();
        if patched.is_empty() || patched == source.trim() || !patched.contains("contract") {
            return Ok(None);
        }
        Ok(Some(patched))
    }

    /// LLM-driven landing page; `Ok(None)`/`Err` both mean "use the fallback".
    async fn llm_landing(
        &self,
        topic: &str,
        research_summary: &str,
        spec: &str,
    ) -> Result<Option<LandingPage>, LlmError> {
        if !self.client.is_configured() {
            return Ok(None);
        }
        let system = "You are the MERCURY developer specialist. You build deployable \
                      single-file HTML/CSS landing pages (inline CSS, no external assets, \
                      no scripts required). Reply with JSON only.";
        let user = format!(
            "Task: {spec}\n\nTopic: {topic}\n\nResearch report (JSON):\n{research_summary}\n\n\
             Reply with JSON: {{\"company\": \"brand name\", \"tagline\": \"short tagline\", \
             \"html\": \"complete standalone HTML document\"}}."
        );
        let reply: Value = match self.client.chat_json(system, &user).await {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!("llm landing page failed, using deterministic fallback: {e}");
                return Ok(None);
            }
        };
        let html = reply["html"].as_str().unwrap_or("").to_string();
        if !html.to_ascii_lowercase().contains("<html") {
            return Ok(None);
        }
        Ok(Some(LandingPage {
            company: reply["company"].as_str().unwrap_or("Startup").to_string(),
            tagline: reply["tagline"]
                .as_str()
                .unwrap_or("Ship faster")
                .to_string(),
            filename: "index.html".to_string(),
            html,
        }))
    }
}

// --- deterministic patch engine ---------------------------------------------

/// Deterministic patcher: preset contracts get their known surgical fixes;
/// everything else is patched rule-by-rule from the findings. Public so
/// callers can force deterministic mode explicitly.
pub fn deterministic_patch(contract_name: &str, source: &str, findings: &[Finding]) -> String {
    if contract_name == "AccessControlVault"
        && let Some(p) = patch_access_control_vault(source)
    {
        return p;
    }
    if contract_name == "AccountingPool"
        && let Some(p) = patch_accounting_pool(source)
    {
        return p;
    }
    if contract_name == "TreasuryVault"
        && let Some(p) = patch_treasury_vault(source)
    {
        return p;
    }
    patch_from_findings(source, findings)
}

/// Minimal fix for the benchmark vault: owner checks in the same style the
/// contract already uses (`if (msg.sender != owner) revert NotOwner();`).
fn patch_access_control_vault(source: &str) -> Option<String> {
    let anchor_set = "    function setTreasury(address newTreasury) external {\n";
    let anchor_sweep = "    function sweep() external {\n";
    let guard = "        if (msg.sender != owner) revert NotOwner();\n";
    if !source.contains(anchor_set) || !source.contains(anchor_sweep) {
        return None;
    }
    let mut patched = source.replace(anchor_set, &format!("{anchor_set}{guard}"));
    patched = patched.replace(anchor_sweep, &format!("{anchor_sweep}{guard}"));
    (patched != source).then_some(patched)
}

/// Minimal fix for the benchmark pool: debit the full payout (amount + bonus)
/// from the recorded balance and total accounting.
fn patch_accounting_pool(source: &str) -> Option<String> {
    let old = "        uint256 bonus = (amount * BONUS_BPS) / 10_000;\n        balances[msg.sender] -= amount;\n        totalAccounted -= amount;\n        (bool ok,) = msg.sender.call{value: amount + bonus}(\"\");";
    let new = "        uint256 bonus = (amount * BONUS_BPS) / 10_000;\n        uint256 payout = amount + bonus;\n        if (balances[msg.sender] < payout) revert InsufficientBalance();\n        balances[msg.sender] -= payout;\n        totalAccounted -= payout;\n        (bool ok,) = msg.sender.call{value: payout}(\"\");";
    source.contains(old).then(|| source.replace(old, new))
}

/// Minimal fix for the flagship treasury vault: an owner check at the top of
/// withdraw(), in the same style the contract already uses
/// (`if (msg.sender != owner) revert NotOwner();`).
fn patch_treasury_vault(source: &str) -> Option<String> {
    let anchor = "    function withdraw(address to, uint256 amount) external {\n";
    let guard = "        if (msg.sender != owner) revert NotOwner();\n";
    if !source.contains(anchor) {
        return None;
    }
    let patched = source.replace(anchor, &format!("{anchor}{guard}"));
    (patched != source).then_some(patched)
}

/// Rule-based patching of pasted sources: applies an owner guard to
/// parameterless functions flagged for missing access control, when an
/// `owner` variable exists. Conservative: skips anything ambiguous.
fn patch_from_findings(source: &str, findings: &[Finding]) -> String {
    let mut patched = source.to_string();
    let functions = extract_functions(source);
    let state_vars = extract_state_vars(source, &functions);
    if !state_vars.iter().any(|v| v == "owner") {
        return patched;
    }
    let mut applied = Vec::new();
    for f in findings {
        if !f.title.contains("access control") && !f.invariant.contains("Only the owner") {
            continue;
        }
        let Some(fn_name) = backticked_name(&f.description).or_else(|| backticked_name(&f.title))
        else {
            continue;
        };
        let Some(func) = functions.iter().find(|x| x.name == fn_name) else {
            continue;
        };
        let Some(pos) = patched.find(&func.signature) else {
            continue;
        };
        let brace_pos = pos + func.signature.len() - 1; // signature ends with '{'
        let already_guarded = func.body.contains("msg.sender == owner")
            || func.body.contains("msg.sender != owner")
            || func.body.contains("onlyOwner");
        if already_guarded || applied.contains(&fn_name) {
            continue;
        }
        let guard = "\n        require(msg.sender == owner, \"only owner\");".to_string();
        patched.insert_str(brace_pos + 1, &guard);
        applied.push(fn_name);
    }
    patched
}

/// Line-based diff between the original and patched sources. Deterministic
/// LCS walk; renders the full file with `+`/`-`/` ` prefixes.
fn line_diff(original: &str, patched: &str) -> String {
    let a: Vec<&str> = original.lines().collect();
    let b: Vec<&str> = patched.lines().collect();
    let (n, m) = (a.len(), b.len());
    // LCS lengths.
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = String::from("--- a/contract.sol\n+++ b/contract.sol\n");
    let (mut i, mut j) = (0usize, 0usize);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            out.push_str(&format!("  {}\n", a[i]));
            i += 1;
            j += 1;
        } else if j < m && (i == n || dp[i][j + 1] >= dp[i + 1][j]) {
            out.push_str(&format!("+ {}\n", b[j]));
            j += 1;
        } else {
            out.push_str(&format!("- {}\n", a[i]));
            i += 1;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Deterministic landing page builder
// ---------------------------------------------------------------------------

/// Derives a deterministic brand from the topic keywords.
fn derive_brand(topic: &str) -> (String, String) {
    let lower = topic.to_ascii_lowercase();
    if lower.contains("ai") || lower.contains("agent") {
        (
            "Nova AI".to_string(),
            "Autonomous growth for ambitious teams".to_string(),
        )
    } else if lower.contains("audit") || lower.contains("security") {
        (
            "Sentinel Labs".to_string(),
            "Security that proves itself".to_string(),
        )
    } else if lower.contains("defi") || lower.contains("finance") {
        (
            "Ledgerline".to_string(),
            "Onchain finance, made simple".to_string(),
        )
    } else {
        let slug = title_case_topic(topic);
        (format!("{slug} HQ"), format!("{slug}, done right"))
    }
}

/// Builds the deterministic single-file landing page. The page is complete
/// (nav, hero, features, differentiators from the research, pricing,
/// testimonials, CTA, footer), fully self-contained and reproducible.
fn build_landing_page(topic: &str, report: &ResearchReport) -> LandingPage {
    let (company, tagline) = derive_brand(topic);
    let differentiators: Vec<String> = report
        .competitors
        .iter()
        .map(|c| format!("<li><strong>{}</strong> — {}</li>", c.name, c.takeaway))
        .collect();
    let differentiators_html = if differentiators.is_empty() {
        "<li>Research-backed positioning</li>".to_string()
    } else {
        differentiators.join("\n            ")
    };
    let recommendations: Vec<String> = report
        .recommendations
        .iter()
        .map(|r| format!("<li>{r}</li>"))
        .collect();
    let recommendations_html = if recommendations.is_empty() {
        "<li>Iterate fast with measurable results</li>".to_string()
    } else {
        recommendations.join("\n            ")
    };

    let html = LANDING_PAGE_TEMPLATE
        .replace("__COMPANY__", &company)
        .replace("__TAGLINE__", &tagline)
        .replace("__HERO_TITLE__", &format!("{company}: {tagline}"))
        .replace("__DIFFERENTIATORS__", &differentiators_html)
        .replace("__RECOMMENDATIONS__", &recommendations_html);

    LandingPage {
        company,
        tagline,
        filename: "index.html".to_string(),
        html,
    }
}

/// Standalone HTML/CSS landing page template (dark, gradient accent, no
/// external assets). Placeholders: `__COMPANY__`, `__TAGLINE__`,
/// `__HERO_TITLE__`, `__DIFFERENTIATORS__`, `__RECOMMENDATIONS__`.
const LANDING_PAGE_TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>__COMPANY__ — __TAGLINE__</title>
<style>
  :root {
    --bg: #0b1020;
    --panel: #121a33;
    --panel-2: #182344;
    --text: #e7ecf7;
    --muted: #9aa7c7;
    --accent: #7c5cff;
    --accent-2: #35d0ba;
    --radius: 14px;
  }
  * { margin: 0; padding: 0; box-sizing: border-box; }
  body {
    background: var(--bg);
    color: var(--text);
    font-family: ui-sans-serif, system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
    line-height: 1.6;
  }
  .wrap { max-width: 1080px; margin: 0 auto; padding: 0 24px; }
  nav {
    display: flex; justify-content: space-between; align-items: center;
    padding: 20px 0; position: sticky; top: 0;
    background: rgba(11, 16, 32, 0.92); backdrop-filter: blur(8px);
  }
  .logo { font-weight: 700; font-size: 1.25rem; letter-spacing: 0.5px; }
  .logo span { color: var(--accent); }
  .nav-links { display: flex; gap: 24px; color: var(--muted); font-size: 0.95rem; }
  .btn {
    display: inline-block; padding: 12px 22px; border-radius: 999px;
    font-weight: 600; text-decoration: none; border: 1px solid transparent;
    cursor: pointer;
  }
  .btn-primary { background: linear-gradient(135deg, var(--accent), #5b8cff); color: #fff; }
  .btn-ghost { border-color: #2a365c; color: var(--text); }
  .hero {
    text-align: center; padding: 90px 0 60px;
    background: radial-gradient(ellipse 70% 55% at 50% -10%, rgba(124, 92, 255, 0.35), transparent 70%);
  }
  .hero h1 { font-size: clamp(2rem, 5vw, 3.2rem); max-width: 800px; margin: 0 auto 18px; line-height: 1.15; }
  .hero p { color: var(--muted); font-size: 1.15rem; max-width: 640px; margin: 0 auto 32px; }
  .hero .cta { display: flex; gap: 14px; justify-content: center; flex-wrap: wrap; }
  .strip {
    display: flex; flex-wrap: wrap; gap: 12px; justify-content: center;
    padding: 26px 0; color: var(--muted); font-size: 0.9rem;
  }
  .strip span {
    background: var(--panel); border: 1px solid #223055; border-radius: 999px; padding: 6px 14px;
  }
  section { padding: 56px 0; }
  section h2 { font-size: 1.8rem; margin-bottom: 12px; }
  section .lede { color: var(--muted); max-width: 640px; margin-bottom: 32px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 18px; }
  .card {
    background: var(--panel); border: 1px solid #223055; border-radius: var(--radius);
    padding: 24px;
  }
  .card h3 { margin-bottom: 8px; font-size: 1.05rem; }
  .card p { color: var(--muted); font-size: 0.95rem; }
  .steps { counter-reset: step; display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 18px; }
  .step { position: relative; padding-left: 52px; }
  .step::before {
    counter-increment: step; content: counter(step);
    position: absolute; left: 0; top: 0; width: 36px; height: 36px;
    display: flex; align-items: center; justify-content: center;
    background: linear-gradient(135deg, var(--accent), var(--accent-2));
    border-radius: 50%; font-weight: 700;
  }
  .pricing { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 18px; }
  .price-card {
    background: var(--panel); border: 1px solid #223055; border-radius: var(--radius);
    padding: 28px; text-align: center;
  }
  .price-card.hot { border-color: var(--accent); background: var(--panel-2); }
  .price { font-size: 2rem; font-weight: 700; margin: 12px 0; }
  .price small { font-size: 0.9rem; color: var(--muted); font-weight: 400; }
  .price-card ul { list-style: none; margin: 18px 0; color: var(--muted); font-size: 0.95rem; }
  .price-card li { padding: 4px 0; }
  .quote-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 18px; }
  .quote { background: var(--panel); border-radius: var(--radius); padding: 22px; }
  .quote p { font-size: 0.95rem; margin-bottom: 10px; }
  .quote .who { color: var(--muted); font-size: 0.85rem; }
  .cta-band {
    text-align: center; padding: 64px 0;
    background: radial-gradient(ellipse 60% 90% at 50% 100%, rgba(53, 208, 186, 0.18), transparent 70%);
  }
  .cta-band h2 { margin-bottom: 10px; }
  .cta-band p { color: var(--muted); margin-bottom: 26px; }
  ul.checklist { list-style: none; }
  ul.checklist li { padding: 6px 0 6px 28px; position: relative; color: var(--text); }
  ul.checklist li::before { content: "✓"; position: absolute; left: 0; color: var(--accent-2); font-weight: 700; }
  footer { border-top: 1px solid #1c2547; padding: 32px 0; color: var(--muted); font-size: 0.9rem; text-align: center; }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
</style>
</head>
<body>
  <nav class="wrap">
    <div class="logo">__COMPANY__<span>.</span></div>
    <div class="nav-links">
      <span>Features</span><span>How it works</span><span>Pricing</span>
    </div>
    <a class="btn btn-primary" href="#start">Get started</a>
  </nav>

  <header class="hero wrap" id="start">
    <h1>__HERO_TITLE__</h1>
    <p>__TAGLINE__. Launch in minutes with a page that is fast, self-contained and built to convert.</p>
    <div class="cta">
      <a class="btn btn-primary" href="#pricing">Start free</a>
      <a class="btn btn-ghost" href="#features">See features</a>
    </div>
    <div class="strip">
      <span>No credit card required</span>
      <span>Deploy anywhere</span>
      <span>Zero external dependencies</span>
    </div>
  </header>

  <section class="wrap" id="features">
    <h2>Everything you need to launch</h2>
    <p class="lede">A focused toolkit for shipping and iterating on a modern landing page.</p>
    <div class="grid">
      <div class="card"><h3>Blazing fast</h3><p>A single static file with no render-blocking assets loads instantly everywhere.</p></div>
      <div class="card"><h3>Conversion-first</h3><p>Hero, social proof and clear calls to action arranged to maximise sign-ups.</p></div>
      <div class="card"><h3>Responsive by default</h3><p>Modern CSS grid and fluid type look great on every screen size.</p></div>
      <div class="card"><h3>Privacy friendly</h3><p>No third-party trackers or external requests; your visitors stay yours.</p></div>
      <div class="card"><h3>Easy to edit</h3><p>One file, clear sections, semantic markup: change copy in seconds.</p></div>
      <div class="card"><h3>Portable</h3><p>Host it on any static host, IPFS or your own server with zero build step.</p></div>
    </div>
  </section>

  <section class="wrap">
    <h2>Built differently</h2>
    <p class="lede">What the market taught us — applied to this page.</p>
    <ul class="checklist">
      __DIFFERENTIATORS__
    </ul>
  </section>

  <section class="wrap">
    <h2>How it works</h2>
    <p class="lede">Three steps from brief to live page.</p>
    <div class="steps">
      <div class="step"><h3>Research</h3><p>Competitor landscape mapped so the page speaks to a real gap.</p></div>
      <div class="step"><h3>Build</h3><p>A polished single-file page assembled from the research.</p></div>
      <div class="step"><h3>Verify</h3><p>Independent checks confirm the page works before it ships.</p></div>
    </div>
  </section>

  <section class="wrap" id="pricing">
    <h2>Simple pricing</h2>
    <p class="lede">Start free, upgrade when you grow.</p>
    <div class="pricing">
      <div class="price-card">
        <h3>Starter</h3>
        <div class="price">$0<small>/mo</small></div>
        <ul><li>1 landing page</li><li>Core sections</li><li>Static hosting</li></ul>
        <a class="btn btn-ghost" href="#start">Get started</a>
      </div>
      <div class="price-card hot">
        <h3>Growth</h3>
        <div class="price">$29<small>/mo</small></div>
        <ul><li>Unlimited pages</li><li>Research-driven copy</li><li>A/B testing support</li></ul>
        <a class="btn btn-primary" href="#start">Start free trial</a>
      </div>
      <div class="price-card">
        <h3>Scale</h3>
        <div class="price">$99<small>/mo</small></div>
        <ul><li>Everything in Growth</li><li>Priority verification</li><li>Custom integrations</li></ul>
        <a class="btn btn-ghost" href="#start">Contact us</a>
      </div>
    </div>
  </section>

  <section class="wrap">
    <h2>Teams ship faster with __COMPANY__</h2>
    <div class="quote-grid">
      <div class="quote"><p>"From brief to live page in an afternoon. The research-backed copy made the difference."</p><div class="who">Product lead, seed-stage startup</div></div>
      <div class="quote"><p>"One file, no build step, deploys anywhere. Exactly what we needed pre-launch."</p><div class="who">Founder, dev tools company</div></div>
      <div class="quote"><p>"The competitor takeaways on the page turned our positioning from guesswork into strategy."</p><div class="who">Growth manager, AI startup</div></div>
    </div>
  </section>

  <section class="cta-band wrap">
    <h2>Launch your page today</h2>
    <p>Join teams shipping faster with a page built on real research.</p>
    <a class="btn btn-primary" href="#pricing">Start free</a>
  </section>

  <footer>
    <div class="wrap">© 2026 __COMPANY__ — __TAGLINE__</div>
  </footer>
</body>
</html>
"##;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        CreateMissionRequest, Finding, MissionMode, Severity, TaskKind, WalletRole,
    };
    use crate::util::{keccak_hex, parse_avax};
    use alloy::primitives::U256;
    use std::time::Duration;

    fn audit_req(budget: &str) -> CreateMissionRequest {
        CreateMissionRequest {
            mode: MissionMode::Audit,
            title: Some("Demo audit".to_string()),
            prompt: "Audit the benchmark vault".to_string(),
            budget_avax: budget.to_string(),
            target_id: Some("access-control-vault".to_string()),
            source: None,
            max_retries: Some(1),
            deadline_minutes: Some(60),
        }
    }

    fn mission_req(budget: &str) -> CreateMissionRequest {
        CreateMissionRequest {
            mode: MissionMode::Mission,
            title: Some("Landing page mission".to_string()),
            prompt: "Research three competitors for an AI startup landing page, build the page, verify it works"
                .to_string(),
            budget_avax: budget.to_string(),
            target_id: None,
            source: None,
            max_retries: Some(2),
            deadline_minutes: Some(60),
        }
    }

    fn wei_sum(amounts: &[String]) -> U256 {
        amounts
            .iter()
            .fold(U256::ZERO, |acc, a| acc + parse_avax(a).unwrap())
    }

    #[test]
    fn split_budget_is_exact_and_deterministic() {
        for budget in ["1.0", "0.1", "2.5", "10", "0.000000000000000001"] {
            let wei = parse_avax(budget).unwrap();
            let shares = split_budget(wei, &AUDIT_SPLIT_BPS).unwrap();
            assert_eq!(
                allocated_sum(&shares),
                wei,
                "audit split must sum to budget"
            );
            let again = split_budget(wei, &AUDIT_SPLIT_BPS).unwrap();
            assert_eq!(shares, again, "split must be deterministic");
        }
    }

    #[test]
    fn decompose_mode_a_is_deterministic_and_within_budget() {
        let buyer = BuyerAgent::offline();
        let req = audit_req("1.5");
        let plan = buyer.decompose_mission(&req).unwrap();

        assert_eq!(plan.mode, MissionMode::Audit);
        assert_eq!(plan.subtasks.len(), 2);
        assert_eq!(plan.subtasks[0].kind, TaskKind::Audit);
        assert_eq!(plan.subtasks[0].role, WalletRole::Researcher);
        assert_eq!(plan.subtasks[1].kind, TaskKind::Remediate);
        assert_eq!(plan.subtasks[1].role, WalletRole::Developer);
        assert_eq!(
            parse_avax(&plan.allocated_avax).unwrap(),
            parse_avax(&plan.total_budget_avax).unwrap(),
            "allocated must equal the requested budget"
        );
        assert_eq!(
            wei_sum(
                &plan
                    .subtasks
                    .iter()
                    .map(|s| s.max_budget_avax.clone())
                    .collect::<Vec<_>>()
            ),
            parse_avax(&req.budget_avax).unwrap()
        );
        assert_eq!(plan.subtasks[0].max_budget_avax, "0.825");
        assert_eq!(plan.subtasks[1].max_budget_avax, "0.675");
        assert_eq!(plan.provider, "deterministic");

        let again = buyer.decompose_mission(&req).unwrap();
        assert_eq!(
            serde_json::to_string(&plan).unwrap(),
            serde_json::to_string(&again).unwrap(),
            "decomposition must be deterministic"
        );
    }

    #[test]
    fn decompose_mode_b_is_deterministic_and_within_budget() {
        let buyer = BuyerAgent::offline();
        let req = mission_req("3.0");
        let plan = buyer.decompose_mission(&req).unwrap();

        assert_eq!(plan.mode, MissionMode::Mission);
        assert_eq!(plan.subtasks.len(), 3);
        assert_eq!(plan.subtasks[0].kind, TaskKind::Research);
        assert_eq!(plan.subtasks[0].role, WalletRole::Researcher);
        assert_eq!(plan.subtasks[1].kind, TaskKind::Develop);
        assert_eq!(plan.subtasks[1].role, WalletRole::Developer);
        assert_eq!(plan.subtasks[2].kind, TaskKind::Verify);
        assert_eq!(plan.subtasks[2].role, WalletRole::Verifier);
        assert_eq!(
            parse_avax(&plan.allocated_avax).unwrap(),
            parse_avax(&plan.total_budget_avax).unwrap()
        );
        assert_eq!(
            wei_sum(
                &plan
                    .subtasks
                    .iter()
                    .map(|s| s.max_budget_avax.clone())
                    .collect::<Vec<_>>()
            ),
            parse_avax(&req.budget_avax).unwrap()
        );
        assert_eq!(plan.subtasks[0].max_budget_avax, "0.9");
        assert_eq!(plan.subtasks[1].max_budget_avax, "1.65");
        assert_eq!(plan.subtasks[2].max_budget_avax, "0.45");
        // Budgets are reserved per subtask with the mission's retry policy.
        assert!(plan.subtasks.iter().all(|s| s.max_retries == 2));

        let again = buyer.decompose_mission(&req).unwrap();
        assert_eq!(
            serde_json::to_string(&plan).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }

    #[test]
    fn decompose_rejects_invalid_budget() {
        let buyer = BuyerAgent::offline();
        assert!(buyer.decompose_mission(&audit_req("abc")).is_err());
        assert!(buyer.decompose_mission(&audit_req("")).is_err());
        assert!(
            buyer
                .decompose_mission(&audit_req("0.1234567890123456789"))
                .is_err()
        );
    }

    #[tokio::test]
    async fn mode_a_audit_preset_access_control_is_deterministic() {
        let agent = AuditorResearcherAgent::offline();
        let task = ResearcherTask::Audit {
            target: AuditTarget::Preset {
                id: "access-control-vault".to_string(),
            },
            spec: "audit benchmark".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();

        assert_eq!(work.provider, "deterministic");
        assert!(!work.findings.is_empty());
        let finding = &work.findings[0];
        assert_eq!(finding.id, "F-01");
        assert_eq!(finding.severity, Severity::Critical);
        assert!(
            finding
                .title
                .to_ascii_lowercase()
                .contains("access control")
        );
        assert_eq!(
            finding.invariant,
            "Only the owner can change the treasury or move funds"
        );
        assert!(!finding.proven && !finding.remediated);

        let test = work
            .invariant_test
            .as_ref()
            .expect("invariant test present");
        assert!(test.contains("pragma solidity ^0.8.24"));
        assert!(test.contains("forge-std/Test.sol"));
        assert!(test.contains("AccessControlVault"));
        assert!(test.contains("invariant_onlyOwnerSetsTreasury"));
        assert!(test.contains("invariant_onlyOwnerSweeps"));
        assert!(test.contains("target.setTreasury"));
        assert!(test.contains("target.sweep"));

        assert!(work.deliverable.content.contains("## Findings"));
        assert!(work.deliverable.content.contains("```solidity"));
        assert!(work.deliverable.deliverable_hash.starts_with("0x"));
        assert_eq!(work.deliverable.deliverable_hash.len(), 66);
        assert_eq!(work.deliverable.kind, "report");

        let again = agent.execute(&task).await.unwrap();
        assert_eq!(
            serde_json::to_string(&work).unwrap(),
            serde_json::to_string(&again).unwrap(),
            "offline audit must be deterministic"
        );
    }

    #[tokio::test]
    async fn mode_a_audit_preset_accounting_pool_is_deterministic() {
        let agent = AuditorResearcherAgent::offline();
        let task = ResearcherTask::Audit {
            target: AuditTarget::Preset {
                id: "accounting-pool".to_string(),
            },
            spec: "audit benchmark".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();

        assert!(!work.findings.is_empty());
        let finding = &work.findings[0];
        assert_eq!(finding.severity, Severity::High);
        assert!(finding.title.to_ascii_lowercase().contains("bonus"));
        assert!(finding.description.contains("25%"));

        let test = work
            .invariant_test
            .as_ref()
            .expect("invariant test present");
        assert!(test.contains("AccountingPool"));
        assert!(test.contains("invariant_withdrawPayoutFullyDebited"));
        assert!(test.contains("target.balances"));
        assert!(test.contains("withdrawal payout was not fully debited"));
    }

    #[tokio::test]
    async fn mode_a_audit_preset_treasury_vault_is_deterministic() {
        let agent = AuditorResearcherAgent::offline();
        let task = ResearcherTask::Audit {
            target: AuditTarget::Preset {
                id: "treasury-vault".to_string(),
            },
            spec: "audit benchmark".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();

        assert!(!work.findings.is_empty());
        let finding = &work.findings[0];
        assert_eq!(finding.id, "F-01");
        assert_eq!(finding.severity, Severity::Critical);
        assert!(finding.title.to_ascii_lowercase().contains("withdraw"));
        assert_eq!(
            finding.invariant,
            "Only the owner can move funds out of the vault"
        );
        assert!(!finding.proven && !finding.remediated);

        let test = work
            .invariant_test
            .as_ref()
            .expect("invariant test present");
        assert!(test.contains("pragma solidity ^0.8.24"));
        assert!(test.contains("forge-std/Test.sol"));
        assert!(test.contains("TreasuryVault"));
        assert!(test.contains("invariant_onlyOwnerWithdraws"));
        assert!(test.contains("invariant_ownerCanWithdraw"));
        assert!(test.contains("target.withdraw"));
        assert!(test.contains("non-owner drained the vault"));

        assert!(work.deliverable.content.contains("## Findings"));

        // Deterministic across runs.
        let again = agent.execute(&task).await.unwrap();
        assert_eq!(
            serde_json::to_string(&work).unwrap(),
            serde_json::to_string(&again).unwrap(),
            "offline audit must be deterministic"
        );
    }

    #[tokio::test]
    async fn mode_a_audit_unknown_preset_errors() {
        let agent = AuditorResearcherAgent::offline();
        let task = ResearcherTask::Audit {
            target: AuditTarget::Preset {
                id: "does-not-exist".to_string(),
            },
            spec: "audit".to_string(),
        };
        assert!(agent.execute(&task).await.is_err());
    }

    const CUSTOM_BUGGY_VAULT: &str = r##"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

contract CustomVault {
    address public owner;
    address public treasury;

    constructor() {
        owner = msg.sender;
        treasury = msg.sender;
    }

    function setTreasury(address newTreasury) external {
        treasury = newTreasury;
    }

    function guarded() external {
        if (msg.sender != owner) revert();
    }
}
"##;

    #[tokio::test]
    async fn mode_a_custom_source_scanner_flags_missing_access_control() {
        let agent = AuditorResearcherAgent::offline();
        let task = ResearcherTask::Audit {
            target: AuditTarget::Source {
                contract_name: "CustomVault".to_string(),
                source: CUSTOM_BUGGY_VAULT.to_string(),
            },
            spec: "audit pasted source".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();

        // setTreasury mutates state without a guard and `owner` is declared.
        let flagged = work
            .findings
            .iter()
            .any(|f| f.title.contains("setTreasury") && f.title.contains("access control"));
        assert!(
            flagged,
            "scanner should flag setTreasury: {:#?}",
            work.findings
        );
        // guarded() has an explicit check and must not be flagged.
        assert!(!work.findings.iter().any(|f| f.title.contains("guarded")));
        // Deterministic across runs.
        let again = agent.execute(&task).await.unwrap();
        assert_eq!(
            serde_json::to_string(&work).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }

    #[tokio::test]
    async fn mode_b_research_is_deterministic_with_three_competitors() {
        let agent = AuditorResearcherAgent::offline();
        let task = ResearcherTask::Research {
            topic: "AI startup landing page competitors".to_string(),
            spec: "Research three competitors".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();

        let report = work
            .research_report
            .as_ref()
            .expect("research report present");
        assert_eq!(report.generated_by, "deterministic");
        assert_eq!(report.competitors.len(), 3);
        assert!(!report.competitors[0].name.is_empty());
        assert!(report.competitors.iter().all(|c| !c.takeaway.is_empty()));
        assert!(!report.recommendations.is_empty());
        assert!(!report.sources.is_empty());
        assert!(work.deliverable.content.contains("## Competitor landscape"));
        assert!(
            work.deliverable
                .content
                .contains(report.competitors[0].name.as_str())
        );

        let again = agent.execute(&task).await.unwrap();
        assert_eq!(
            serde_json::to_string(&work).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }

    #[tokio::test]
    async fn mode_a_patch_access_control_is_surgical_and_deterministic() {
        let agent = DeveloperPatcherAgent::offline();
        // Findings as produced by the deterministic audit above.
        let findings = vec![Finding {
            id: "F-01".to_string(),
            title: "Missing access control on setTreasury and sweep".to_string(),
            severity: Severity::Critical,
            description: "setTreasury and sweep have no caller check".to_string(),
            invariant: "Only the owner can change the treasury or move funds".to_string(),
            proven: false,
            remediated: false,
        }];
        let task = DeveloperTask::Patch {
            source: DEMO_AUDIT_TARGETS_SOURCE.to_string(),
            contract_name: "AccessControlVault".to_string(),
            findings,
            spec: "patch the vault".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();

        let patched = work
            .patched_source
            .as_ref()
            .expect("patched source present");
        assert_ne!(patched, DEMO_AUDIT_TARGETS_SOURCE);
        assert!(patched.contains("function setTreasury(address newTreasury) external {\n        if (msg.sender != owner) revert NotOwner();"));
        assert!(patched.contains(
            "function sweep() external {\n        if (msg.sender != owner) revert NotOwner();"
        ));
        // Surgical: the rest of the file is untouched (only two guard lines added).
        assert_eq!(
            patched.lines().count(),
            DEMO_AUDIT_TARGETS_SOURCE.lines().count() + 2
        );
        // Two existing guards (one per pause()) plus the two inserted ones.
        assert_eq!(
            patched
                .matches("if (msg.sender != owner) revert NotOwner();")
                .count(),
            4
        );

        let diff = work.patch_diff.as_ref().expect("diff present");
        // Real added lines (the --- / +++ header lines notwithstanding).
        // This patch is a pure insertion, so no removed lines are expected.
        assert!(diff.contains("\n+ "));
        assert!(!diff.contains("\n- "));
        assert_eq!(work.deliverable.kind, "patch");

        let again = agent.execute(&task).await.unwrap();
        assert_eq!(
            serde_json::to_string(&work).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }

    #[tokio::test]
    async fn mode_a_patch_accounting_pool_debits_the_payout() {
        let agent = DeveloperPatcherAgent::offline();
        let findings = vec![Finding {
            id: "F-01".to_string(),
            title: "Withdrawal bonus is paid but never debited".to_string(),
            severity: Severity::High,
            description: "withdraw pays amount + bonus but debits amount".to_string(),
            invariant: "every payout is fully debited".to_string(),
            proven: false,
            remediated: false,
        }];
        let task = DeveloperTask::Patch {
            source: DEMO_AUDIT_TARGETS_SOURCE.to_string(),
            contract_name: "AccountingPool".to_string(),
            findings,
            spec: "patch the pool".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();
        let patched = work
            .patched_source
            .as_ref()
            .expect("patched source present");
        assert!(patched.contains("uint256 payout = amount + bonus;"));
        assert!(
            patched.contains("if (balances[msg.sender] < payout) revert InsufficientBalance();")
        );
        assert!(patched.contains("balances[msg.sender] -= payout;"));
        assert!(patched.contains("totalAccounted -= payout;"));
        assert!(!patched.contains("balances[msg.sender] -= amount;"));
    }

    #[tokio::test]
    async fn mode_a_patch_treasury_vault_adds_owner_check() {
        let agent = DeveloperPatcherAgent::offline();
        let findings = vec![Finding {
            id: "F-01".to_string(),
            title: "Missing access control on withdraw".to_string(),
            severity: Severity::Critical,
            description: "withdraw has no caller check".to_string(),
            invariant: "Only the owner can move funds out of the vault".to_string(),
            proven: false,
            remediated: false,
        }];
        let task = DeveloperTask::Patch {
            source: TREASURY_VAULT_SOURCE.to_string(),
            contract_name: "TreasuryVault".to_string(),
            findings,
            spec: "patch the treasury vault".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();

        let patched = work
            .patched_source
            .as_ref()
            .expect("patched source present");
        assert_ne!(patched, TREASURY_VAULT_SOURCE);
        // The one-line surgical fix: an owner check at the top of withdraw().
        assert!(patched.contains("function withdraw(address to, uint256 amount) external {\n        if (msg.sender != owner) revert NotOwner();"));
        // Surgical: exactly one guard line added, nothing else touched.
        assert_eq!(
            patched.lines().count(),
            TREASURY_VAULT_SOURCE.lines().count() + 1
        );
        assert_eq!(
            patched
                .matches("if (msg.sender != owner) revert NotOwner();")
                .count(),
            TREASURY_VAULT_SOURCE
                .matches("if (msg.sender != owner) revert NotOwner();")
                .count()
                + 1
        );

        let diff = work.patch_diff.as_ref().expect("diff present");
        // Pure insertion: only added lines, no removed lines.
        assert!(diff.contains("\n+ "));
        assert!(!diff.contains("\n- "));

        let again = agent.execute(&task).await.unwrap();
        assert_eq!(
            serde_json::to_string(&work).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }

    #[tokio::test]
    async fn mode_a_patch_custom_source_adds_owner_guard() {
        let agent = DeveloperPatcherAgent::offline();
        let findings = vec![Finding {
            id: "F-01".to_string(),
            title: "State-changing function `setTreasury` lacks explicit access control"
                .to_string(),
            severity: Severity::Medium,
            description: "The `setTreasury` function mutates contract state without a caller check"
                .to_string(),
            invariant: "Only the owner may call `setTreasury`".to_string(),
            proven: false,
            remediated: false,
        }];
        let task = DeveloperTask::Patch {
            source: CUSTOM_BUGGY_VAULT.to_string(),
            contract_name: "CustomVault".to_string(),
            findings,
            spec: "patch pasted source".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();
        let patched = work
            .patched_source
            .as_ref()
            .expect("patched source present");
        assert!(patched.contains("function setTreasury(address newTreasury) external {\n        require(msg.sender == owner, \"only owner\");"));
        // Only setTreasury changes; guarded() is left alone.
        assert_eq!(
            patched
                .matches("require(msg.sender == owner, \"only owner\");")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn mode_b_landing_page_is_deployable_and_deterministic() {
        let agent = DeveloperPatcherAgent::offline();
        let report = deterministic_research("AI startup landing page competitors");
        let task = DeveloperTask::LandingPage {
            topic: "AI startup landing page competitors".to_string(),
            research_summary: serde_json::to_string(&report).unwrap(),
            spec: "build the landing page".to_string(),
        };
        let work = agent.execute(&task).await.unwrap();

        let page = work.landing_page.as_ref().expect("landing page present");
        assert_eq!(page.filename, "index.html");
        assert!(page.html.starts_with("<!DOCTYPE html>"));
        assert!(page.html.contains("</html>"));
        // Self-contained: no external asset references.
        assert!(!page.html.contains("http://") && !page.html.contains("https://"));
        assert!(!page.html.contains("<script"));
        // Research is reflected on the page.
        assert!(page.html.contains(&report.competitors[0].name));
        assert!(page.html.contains(&report.competitors[1].name));
        assert!(page.html.contains(&report.competitors[2].name));
        assert!(
            !page.html.contains("__COMPANY__"),
            "template placeholders must be replaced"
        );
        assert_eq!(work.deliverable.kind, "artifact");

        let again = agent.execute(&task).await.unwrap();
        assert_eq!(
            serde_json::to_string(&work).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }

    #[tokio::test]
    async fn network_failure_falls_back_without_crashing() {
        // Unreachable endpoint + fake key: every LLM call fails, so all three
        // agents must still return Ok with deterministic output.
        let broken = LlmClient::custom(
            "http://127.0.0.1:9/v1",
            Some("test-key".to_string()),
            "test-model",
            Duration::from_millis(500),
        );
        assert!(broken.is_configured());
        assert!(broken.chat("s", "u").await.is_err());

        let auditor = AuditorResearcherAgent::with_client(broken.clone());
        let audit_task = ResearcherTask::Audit {
            target: AuditTarget::Preset {
                id: "access-control-vault".to_string(),
            },
            spec: "audit".to_string(),
        };
        let work = auditor.execute(&audit_task).await.unwrap();
        assert_eq!(work.provider, "deterministic");
        assert!(!work.findings.is_empty());

        let patcher = DeveloperPatcherAgent::with_client(broken.clone());
        let patch_task = DeveloperTask::LandingPage {
            topic: "AI startup landing page".to_string(),
            research_summary: "{}".to_string(),
            spec: "build".to_string(),
        };
        let page = patcher.execute(&patch_task).await.unwrap();
        assert_eq!(page.provider, "deterministic");
        assert!(page.landing_page.is_some());

        let buyer = BuyerAgent::with_client(broken);
        let plan = buyer.decompose_mission(&audit_req("1.0")).unwrap();
        assert_eq!(plan.provider, "deterministic");
    }

    #[test]
    fn offline_client_errors_without_network() {
        let client = LlmClient::offline();
        assert!(!client.is_configured());
        assert_eq!(client.describe(), "deterministic");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt.block_on(client.chat("s", "u")).unwrap_err();
        assert_eq!(err, LlmError::NoApiKey);
    }

    #[test]
    fn deliverable_hashes_are_keccak_and_stable() {
        let agent = AuditorResearcherAgent::offline();
        let task = ResearcherTask::Audit {
            target: AuditTarget::Preset {
                id: "accounting-pool".to_string(),
            },
            spec: "audit".to_string(),
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let work = rt.block_on(agent.execute(&task)).unwrap();
        let hash = &work.deliverable.deliverable_hash;
        assert_eq!(hash, &keccak_hex(&work.deliverable.content));
        assert_eq!(hash.len(), 66);
        assert!(hash.starts_with("0x"));
        let evidence = &work.deliverable.evidence_hash;
        assert_eq!(evidence.len(), 66);
        assert!(evidence.starts_with("0x"));
    }

    #[test]
    fn line_diff_marks_additions_and_removals() {
        let a = "line one\nline two\nline three\n";
        let b = "line one\nline two changed\nline three\n";
        let diff = line_diff(a, b);
        assert!(diff.contains("\n- line two"));
        assert!(diff.contains("\n+ line two changed"));
        // Identical inputs produce a context-only diff (no +/- lines, the
        // --- / +++ header lines notwithstanding).
        let same = line_diff(a, a);
        assert!(!same.contains("\n+ "));
        assert!(!same.contains("\n- "));
    }

    #[test]
    fn scanner_extracts_functions_and_state_vars() {
        let functions = extract_functions(DEMO_AUDIT_TARGETS_SOURCE);
        let names: Vec<&str> = functions.iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&"setTreasury"));
        assert!(names.contains(&"sweep"));
        assert!(names.contains(&"withdraw"));
        assert!(names.contains(&"deposit"));
        assert!(names.contains(&"pause"));
        // interface functions are skipped: they have no body brace.
        assert!(!names.contains(&"paused"));

        let state_vars = extract_state_vars(DEMO_AUDIT_TARGETS_SOURCE, &functions);
        assert!(state_vars.contains(&"owner".to_string()));
        assert!(state_vars.contains(&"treasury".to_string()));
        assert!(state_vars.contains(&"balances".to_string()));
        assert!(state_vars.contains(&"totalAccounted".to_string()));
    }

    #[test]
    fn audit_report_markdown_lists_every_finding() {
        let report = access_control_vault_audit();
        let md = report.to_markdown();
        assert!(md.contains("F-01"));
        assert!(md.contains("critical"));
        assert!(md.contains(&report.findings[0].title));
        assert!(md.contains("```solidity"));
    }
}
