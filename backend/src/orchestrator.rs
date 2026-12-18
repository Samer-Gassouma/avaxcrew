//! MERCURY autonomous mission orchestrator.
//!
//! Implements the full marketplace lifecycle on the Avalanche Fuji testnet:
//!
//! 1. The buyer decomposes the mission into tasks and opens the mission
//!    onchain (budget escrowed via `createMission`).
//! 2. Each task is created onchain with an independent verifier, spec hash,
//!    max budget and retry limit.
//! 3. Registered specialists are discovered from the registry; competing
//!    proposals are collected and the best bid (lowest price, then reputation,
//!    then address — fully deterministic tie-breaking) is accepted, which
//!    reserves the price from the mission budget.
//! 4. The specialist executes real work through the configured
//!    chat-completions HTTP API; when no provider is configured (or the
//!    response is unusable) a deterministic template bank produces the
//!    deliverable, so the demo never stalls.
//! 5. The independent verifier runs the deterministic engine in
//!    [`verifier`] (real local EVM test runs for audit mode, structural
//!    checks for mission mode).
//! 6. `verifyAndSettle` settles the task: pass pays the specialist and
//!    raises reputation; fail with retries left reopens the task for the
//!    same specialist; exhausted retries fail the task and return the price
//!    to the mission budget.
//! 7. After every task is settled the buyer reclaims the unused budget and
//!    the mission completes. Every step is emitted as a typed
//!    [`MissionEvent`] ready for WebSocket streaming.
//!
//! When the contract addresses or signing keys are not configured the
//! orchestrator runs on the built-in simulated chain that mirrors the escrow
//! rules exactly (flagged on every event), keeping end-to-end runs possible
//! without a wallet.
//!
//! Required dependencies (Cargo.toml):
//!
//! ```toml
//! [dependencies]
//! serde = { version = "1", features = ["derive"] }
//! serde_json = "1"
//! sha3 = "0.10"
//! tokio = { version = "1", features = ["rt-multi-thread", "macros", "sync", "time"] }
//! reqwest = { version = "0.12", features = ["json"] }
//! k256 = { version = "0.13", features = ["ecdsa"] }
//! ```

pub use crate::verifier;

use k256::ecdsa::SigningKey;
use serde::{Deserialize, Serialize};
use sha3::{Digest, Keccak256};
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

pub use verifier::{
    DeliverableKind, VerificationKind, VerificationReport, content_hash, forge_available,
    keccak256_hex,
};

/// Snowtrace explorer base for Fuji transaction links.
pub const SNOWTRACE_TX_BASE: &str = "https://testnet.snowtrace.io/tx/";
/// Snowtrace explorer base for Fuji address links.
pub const SNOWTRACE_ADDRESS_BASE: &str = "https://testnet.snowtrace.io/address/";

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum ChainError {
    Rpc(String),
    Revert(String),
    NotConfigured(String),
    Decode(String),
    Timeout(String),
}

impl fmt::Display for ChainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChainError::Rpc(m) => write!(f, "rpc: {m}"),
            ChainError::Revert(m) => write!(f, "revert: {m}"),
            ChainError::NotConfigured(m) => write!(f, "not configured: {m}"),
            ChainError::Decode(m) => write!(f, "decode: {m}"),
            ChainError::Timeout(m) => write!(f, "timeout: {m}"),
        }
    }
}

impl std::error::Error for ChainError {}

#[derive(Debug)]
pub enum LlmError {
    Http(String),
    Parse(String),
}

impl fmt::Display for LlmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LlmError::Http(m) => write!(f, "http: {m}"),
            LlmError::Parse(m) => write!(f, "parse: {m}"),
        }
    }
}

impl std::error::Error for LlmError {}

#[derive(Debug)]
pub enum OrchestratorError {
    InvalidRequest(String),
    Chain(ChainError),
    Verifier(verifier::VerifierError),
    Llm(LlmError),
    Internal(String),
}

impl fmt::Display for OrchestratorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrchestratorError::InvalidRequest(m) => write!(f, "invalid request: {m}"),
            OrchestratorError::Chain(e) => write!(f, "chain: {e}"),
            OrchestratorError::Verifier(e) => write!(f, "verifier: {e}"),
            OrchestratorError::Llm(e) => write!(f, "llm: {e}"),
            OrchestratorError::Internal(m) => write!(f, "internal: {m}"),
        }
    }
}

impl std::error::Error for OrchestratorError {}

impl From<ChainError> for OrchestratorError {
    fn from(e: ChainError) -> Self {
        OrchestratorError::Chain(e)
    }
}

impl From<verifier::VerifierError> for OrchestratorError {
    fn from(e: verifier::VerifierError) -> Self {
        OrchestratorError::Verifier(e)
    }
}

impl From<LlmError> for OrchestratorError {
    fn from(e: LlmError) -> Self {
        OrchestratorError::Llm(e)
    }
}

// ---------------------------------------------------------------------------
// Hex, units and hashing helpers
// ---------------------------------------------------------------------------

/// Lowercase hex without the 0x prefix.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Decode a 0x-prefixed hex string.
pub fn hex_decode(s: &str) -> Result<Vec<u8>, ChainError> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    if !s.is_ascii() {
        return Err(ChainError::Decode("non-ASCII hex".into()));
    }
    if !s.len().is_multiple_of(2) {
        return Err(ChainError::Decode(format!("odd-length hex: {s}")));
    }
    (0..s.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&s[i..i + 2], 16)
                .map_err(|_| ChainError::Decode(format!("bad hex: {s}")))
        })
        .collect()
}

/// Parse a decimal AVAX string (e.g. `"0.1"`) into wei exactly — no floats.
pub fn avax_to_wei(avax: &str) -> Result<u128, OrchestratorError> {
    let avax = avax.trim();
    if avax.is_empty() || avax.starts_with('-') {
        return Err(OrchestratorError::InvalidRequest(format!(
            "invalid AVAX amount: {avax:?}"
        )));
    }
    let (whole, frac) = match avax.split_once('.') {
        Some((w, f)) => (w, f),
        None => (avax, ""),
    };
    if frac.len() > 18 {
        return Err(OrchestratorError::InvalidRequest(format!(
            "more than 18 decimals in AVAX amount: {avax:?}"
        )));
    }
    let whole_wei: u128 = if whole.is_empty() {
        0
    } else {
        whole.parse().map_err(|_| {
            OrchestratorError::InvalidRequest(format!("invalid AVAX amount: {avax:?}"))
        })?
    };
    let mut frac_wei: u128 = 0;
    for c in frac.chars() {
        let d = c.to_digit(10).ok_or_else(|| {
            OrchestratorError::InvalidRequest(format!("invalid AVAX amount: {avax:?}"))
        })?;
        frac_wei = frac_wei * 10 + d as u128;
    }
    for _ in frac.len()..18 {
        frac_wei *= 10;
    }
    whole_wei
        .checked_mul(1_000_000_000_000_000_000)
        .and_then(|w| w.checked_add(frac_wei))
        .ok_or_else(|| {
            OrchestratorError::InvalidRequest(format!("AVAX amount overflows: {avax:?}"))
        })
}

/// Format wei as a decimal AVAX string with trailing zeros trimmed.
pub fn wei_to_avax(wei: u128) -> String {
    let whole = wei / 1_000_000_000_000_000_000;
    let frac = wei % 1_000_000_000_000_000_000;
    if frac == 0 {
        return whole.to_string();
    }
    let mut frac_s = format!("{frac:018}");
    while frac_s.ends_with('0') {
        frac_s.pop();
    }
    format!("{whole}.{frac_s}")
}

/// Deterministic pseudo-random value in `[0, 1)` derived from keccak256(seed).
pub fn pseudo_rand(seed: &str) -> f64 {
    let digest = Keccak256::digest(seed.as_bytes());
    let mut v: u64 = 0;
    for b in &digest[..8] {
        v = (v << 8) | *b as u64;
    }
    v as f64 / u64::MAX as f64
}

// ---------------------------------------------------------------------------
// RLP (transaction encoding)
// ---------------------------------------------------------------------------

/// RLP-encode a byte string.
pub fn rlp_bytes(b: &[u8]) -> Vec<u8> {
    if b.len() == 1 && b[0] < 0x80 {
        return b.to_vec();
    }
    if b.len() < 56 {
        let mut out = vec![0x80 + b.len() as u8];
        out.extend_from_slice(b);
        out
    } else {
        let len_bytes = be_bytes(b.len() as u128);
        let mut out = vec![0xb7 + len_bytes.len() as u8];
        out.extend_from_slice(&len_bytes);
        out.extend_from_slice(b);
        out
    }
}

/// RLP-encode a list of already-encoded items.
pub fn rlp_list(items: &[Vec<u8>]) -> Vec<u8> {
    let mut payload = Vec::new();
    for item in items {
        payload.extend_from_slice(item);
    }
    if payload.len() < 56 {
        let mut out = vec![0xc0 + payload.len() as u8];
        out.extend_from_slice(&payload);
        out
    } else {
        let len_bytes = be_bytes(payload.len() as u128);
        let mut out = vec![0xf7 + len_bytes.len() as u8];
        out.extend_from_slice(&len_bytes);
        out.extend_from_slice(&payload);
        out
    }
}

/// RLP-encode an unsigned integer (minimal big-endian; 0 encodes as empty).
pub fn rlp_uint(v: u128) -> Vec<u8> {
    if v == 0 {
        return Vec::new();
    }
    rlp_bytes(&be_bytes(v))
}

/// RLP-encode a big-endian byte string as an unsigned integer: leading zero
/// bytes are stripped (all-zero encodes as the empty string).
pub fn rlp_uint_bytes(bytes: &[u8]) -> Vec<u8> {
    let start = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len());
    rlp_bytes(&bytes[start..])
}

fn be_bytes(v: u128) -> Vec<u8> {
    let bytes = v.to_be_bytes();
    let start = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len());
    bytes[start..].to_vec()
}

// ---------------------------------------------------------------------------
// Minimal ABI encoding/decoding for the MERCURY contract calls
// ---------------------------------------------------------------------------

/// 4-byte function selector.
pub fn selector(signature: &str) -> [u8; 4] {
    let digest = Keccak256::digest(signature.as_bytes());
    [digest[0], digest[1], digest[2], digest[3]]
}

fn word_from(value: &[u8]) -> [u8; 32] {
    let mut w = [0u8; 32];
    let start = 32usize.saturating_sub(value.len());
    w[start..].copy_from_slice(&value[value.len().saturating_sub(32 - start).min(value.len())..]);
    w
}

fn word_u128(v: u128) -> [u8; 32] {
    word_from(&v.to_be_bytes())
}

fn word_u64(v: u64) -> [u8; 32] {
    let mut w = [0u8; 32];
    w[24..].copy_from_slice(&v.to_be_bytes());
    w
}

fn word_address(addr: &str) -> Result<[u8; 32], ChainError> {
    let raw = hex_decode(addr)?;
    if raw.len() != 20 {
        return Err(ChainError::Decode(format!(
            "expected 20-byte address, got {addr:?}"
        )));
    }
    Ok(word_from(&raw))
}

fn word_bytes32(hex32: &str) -> Result<[u8; 32], ChainError> {
    let raw = hex_decode(hex32)?;
    if raw.len() != 32 {
        return Err(ChainError::Decode(format!(
            "expected 32-byte hash, got {hex32:?}"
        )));
    }
    let mut w = [0u8; 32];
    w.copy_from_slice(&raw);
    Ok(w)
}

/// One argument to [`encode_call`].
#[derive(Clone, Debug)]
pub enum AbiArg {
    Uint(u128),
    UintSmall(u64),
    Address(String),
    Bool(bool),
    Bytes32(String),
    String(String),
}

/// ABI-encode a contract call: selector + static/dynamic arguments.
pub fn encode_call(signature: &str, args: &[AbiArg]) -> Result<Vec<u8>, ChainError> {
    let mut out = selector(signature).to_vec();
    let mut tail: Vec<u8> = Vec::new();
    let mut heads: Vec<[u8; 32]> = Vec::with_capacity(args.len());
    for arg in args {
        match arg {
            AbiArg::String(s) => {
                let offset = args.len() * 32 + tail.len();
                heads.push(word_u64(offset as u64));
                let b = s.as_bytes();
                tail.extend_from_slice(&word_u64(b.len() as u64));
                tail.extend_from_slice(b);
                let pad = (32 - b.len() % 32) % 32;
                tail.extend(std::iter::repeat_n(0u8, pad));
            }
            other => {
                let w = match other {
                    AbiArg::Uint(v) => word_u128(*v),
                    AbiArg::UintSmall(v) => word_u64(*v),
                    AbiArg::Address(a) => word_address(a)?,
                    AbiArg::Bool(b) => {
                        let mut w = [0u8; 32];
                        w[31] = *b as u8;
                        w
                    }
                    AbiArg::Bytes32(h) => word_bytes32(h)?,
                    AbiArg::String(_) => unreachable!(),
                };
                heads.push(w);
            }
        }
    }
    for h in heads {
        out.extend_from_slice(&h);
    }
    out.extend_from_slice(&tail);
    Ok(out)
}

fn decode_word(data: &str, word_idx: usize) -> Result<[u8; 32], ChainError> {
    let raw = hex_decode(data)?;
    if word_idx >= raw.len() / 32 {
        return Err(ChainError::Decode(format!(
            "calldata too short for word {word_idx}"
        )));
    }
    let start = word_idx * 32;
    let mut w = [0u8; 32];
    w.copy_from_slice(&raw[start..start + 32]);
    Ok(w)
}

/// Decode a uint256 (or smaller) ABI word.
pub fn decode_uint(data: &str, word_idx: usize) -> Result<u128, ChainError> {
    let w = decode_word(data, word_idx)?;
    let mut v: u128 = 0;
    for b in w {
        v = (v << 8) | b as u128;
    }
    Ok(v)
}

/// Decode an address ABI word (right-aligned 20 bytes).
pub fn decode_address(data: &str, word_idx: usize) -> Result<String, ChainError> {
    let w = decode_word(data, word_idx)?;
    Ok(format!("0x{}", hex_encode(&w[12..])))
}

/// Decode a bool ABI word.
pub fn decode_bool(data: &str, word_idx: usize) -> Result<bool, ChainError> {
    let w = decode_word(data, word_idx)?;
    Ok(w[31] != 0)
}

/// Decode a bytes32 ABI word back to a 0x hex string.
pub fn decode_bytes32(data: &str, word_idx: usize) -> Result<String, ChainError> {
    let w = decode_word(data, word_idx)?;
    Ok(format!("0x{}", hex_encode(&w)))
}

/// Decode a dynamic string: `word_idx` holds a byte offset to `len + bytes`.
pub fn decode_string(data: &str, word_idx: usize) -> Result<String, ChainError> {
    let offset = decode_uint(data, word_idx)? as usize;
    let raw = hex_decode(data)?;
    if raw.len() < offset.saturating_add(32) {
        return Err(ChainError::Decode("string offset out of range".into()));
    }
    let mut len_bytes = [0u8; 32];
    len_bytes.copy_from_slice(&raw[offset..offset + 32]);
    let mut len: u128 = 0;
    for b in len_bytes {
        len = (len << 8) | b as u128;
    }
    let start = offset + 32;
    if raw.len() < start.saturating_add(len as usize) {
        return Err(ChainError::Decode("string data truncated".into()));
    }
    Ok(String::from_utf8_lossy(&raw[start..start + len as usize]).into_owned())
}

/// Decode one `MercuryRegistry.Agent` record starting at `word_idx`.
/// Returns the agent and the word index of the next record.
#[allow(clippy::type_complexity)]
pub fn decode_agent(data: &str, word_idx: usize) -> Result<(AgentInfo, usize), ChainError> {
    let address = decode_address(data, word_idx)?;
    let name = decode_string(data, word_idx + 1)?;
    let role = decode_string(data, word_idx + 2)?;
    let capabilities = decode_string(data, word_idx + 3)?;
    let base_price_wei = decode_uint(data, word_idx + 4)?;
    let endpoint = decode_string(data, word_idx + 5)?;
    let stake_wei = decode_uint(data, word_idx + 6)?;
    let completed_jobs = decode_uint(data, word_idx + 7)? as u64;
    let failed_jobs = decode_uint(data, word_idx + 8)? as u64;
    let reputation_score = decode_uint(data, word_idx + 9)? as u64;
    let total_earned_wei = decode_uint(data, word_idx + 10)?;
    let active = decode_bool(data, word_idx + 11)?;
    Ok((
        AgentInfo {
            address,
            name,
            role,
            capabilities,
            base_price_avax: wei_to_avax(base_price_wei),
            endpoint,
            stake_avax: wei_to_avax(stake_wei),
            completed_jobs,
            failed_jobs,
            reputation_score,
            total_earned_avax: wei_to_avax(total_earned_wei),
            active,
            balance_avax: "0".to_string(),
            snowtrace_url: String::new(),
            simulated: false,
        },
        word_idx + 12,
    ))
}

// ---------------------------------------------------------------------------
// Signing (legacy EIP-155 transactions)
// ---------------------------------------------------------------------------

/// A local signing account for one marketplace role.
#[derive(Clone)]
pub struct Signer {
    pub address: String,
    key: SigningKey,
}

impl Signer {
    pub fn from_private_key(hex: &str) -> Result<Self, ChainError> {
        let bytes = hex_decode(hex)?;
        if bytes.len() != 32 {
            return Err(ChainError::Decode("private key must be 32 bytes".into()));
        }
        let key = SigningKey::from_slice(&bytes)
            .map_err(|e| ChainError::Decode(format!("bad private key: {e}")))?;
        let address = address_of(&key);
        Ok(Self { address, key })
    }

    /// Sign a legacy transaction and return the raw RLP bytes ready for
    /// `eth_sendRawTransaction`.
    // The flat parameter list mirrors the RLP field order of a legacy tx.
    #[allow(clippy::too_many_arguments)]
    pub fn sign_legacy_tx(
        &self,
        chain_id: u64,
        nonce: u64,
        gas_price: u128,
        gas_limit: u128,
        to: &str,
        value: u128,
        data: &[u8],
    ) -> Result<Vec<u8>, ChainError> {
        let to_bytes = hex_decode(to)?;
        if to_bytes.len() != 20 {
            return Err(ChainError::Decode(format!(
                "expected 20-byte address, got {to:?}"
            )));
        }
        // EIP-155 signing payload: the 6 transaction fields followed by
        // (chain_id, 0, 0). The signed wire transaction, however, carries
        // exactly 9 fields: the 6 fields followed by (v, r, s).
        let signing_fields = vec![
            rlp_uint(nonce as u128),
            rlp_uint(gas_price),
            rlp_uint(gas_limit),
            rlp_bytes(&to_bytes),
            rlp_uint(value),
            rlp_bytes(data),
            rlp_uint(chain_id as u128),
            rlp_bytes(&[]),
            rlp_bytes(&[]),
        ];
        let signing_hash = rlp_list(&signing_fields);
        let digest = Keccak256::new_with_prefix(&signing_hash);
        let (sig, recid) = self
            .key
            .sign_digest_recoverable(digest)
            .map_err(|e| ChainError::Decode(format!("signing failed: {e}")))?;
        let v = chain_id * 2 + 35 + recid.to_byte() as u64;
        let sig_bytes = sig.to_bytes();
        // r and s must be encoded as canonical RLP integers: strip leading
        // zero bytes before RLP-encoding them.
        let r = rlp_uint_bytes(&sig_bytes[..32]);
        let s = rlp_uint_bytes(&sig_bytes[32..]);
        let raw = vec![
            rlp_uint(nonce as u128),
            rlp_uint(gas_price),
            rlp_uint(gas_limit),
            rlp_bytes(&to_bytes),
            rlp_uint(value),
            rlp_bytes(data),
            rlp_uint(v as u128),
            r,
            s,
        ];
        Ok(rlp_list(&raw))
    }
}

/// Derive the checksummed-less 0x address of an ECDSA public key.
pub fn address_of(key: &SigningKey) -> String {
    let point = key.verifying_key().to_encoded_point(false);
    let digest = Keccak256::digest(&point.as_bytes()[1..]);
    format!("0x{}", hex_encode(&digest[12..]))
}

// ---------------------------------------------------------------------------
// JSON-RPC client
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct RpcClient {
    url: String,
    http: reqwest::Client,
    next_id: Arc<AtomicU64>,
}

impl RpcClient {
    pub fn new(url: &str) -> Self {
        Self {
            url: url.to_string(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .expect("client"),
            next_id: Arc::new(AtomicU64::new(1)),
        }
    }

    pub async fn call(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, ChainError> {
        let this = self.clone();
        let method = method.to_string();
        let body = serde_json::json!({
            "jsonrpc": "2.0", "id": this.next_id.fetch_add(1, Ordering::Relaxed), "method": method, "params": params
        });
        let resp = this
            .http
            .post(&this.url)
            .json(&body)
            .send()
            .await
            .map_err(|e| ChainError::Rpc(e.to_string()))?;
        let status = resp.status();
        let value: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ChainError::Rpc(format!("{status}: {e}")))?;
        if let Some(err) = value.get("error") {
            return Err(ChainError::Rpc(err.to_string()));
        }
        value
            .get("result")
            .cloned()
            .ok_or_else(|| ChainError::Rpc(format!("no result in {value}")))
    }

    pub async fn eth_call(&self, to: &str, data: &[u8], from: &str) -> Result<String, ChainError> {
        let result = self
            .call(
                "eth_call",
                serde_json::json!([
                    {"to": to, "data": format!("0x{}", hex_encode(data)), "from": from},
                    "latest"
                ]),
            )
            .await?;
        result
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| ChainError::Decode(format!("eth_call returned {result}")))
    }

    pub async fn nonce(&self, address: &str) -> Result<u64, ChainError> {
        let result = self
            .call(
                "eth_getTransactionCount",
                serde_json::json!([address, "latest"]),
            )
            .await?;
        let s = result
            .as_str()
            .ok_or_else(|| ChainError::Decode(format!("nonce: {result}")))?;
        u64::from_str_radix(s.trim_start_matches("0x"), 16)
            .map_err(|e| ChainError::Decode(format!("nonce {s}: {e}")))
    }

    pub async fn gas_price(&self) -> Result<u128, ChainError> {
        let result = self.call("eth_gasPrice", serde_json::json!([])).await?;
        let s = result
            .as_str()
            .ok_or_else(|| ChainError::Decode(format!("gas price: {result}")))?;
        u128::from_str_radix(s.trim_start_matches("0x"), 16)
            .map_err(|e| ChainError::Decode(format!("gas price {s}: {e}")))
    }

    pub async fn estimate_gas(
        &self,
        from: &str,
        to: &str,
        data: &[u8],
        value: u128,
    ) -> Result<u128, ChainError> {
        let result = self
            .call(
                "eth_estimateGas",
                serde_json::json!([{
                    "from": from,
                    "to": to,
                    "data": format!("0x{}", hex_encode(data)),
                    "value": format!("0x{value:x}")
                }]),
            )
            .await?;
        let s = result
            .as_str()
            .ok_or_else(|| ChainError::Decode(format!("estimate: {result}")))?;
        u128::from_str_radix(s.trim_start_matches("0x"), 16)
            .map_err(|e| ChainError::Decode(format!("estimate {s}: {e}")))
    }

    pub async fn balance(&self, address: &str) -> Result<u128, ChainError> {
        let result = self
            .call("eth_getBalance", serde_json::json!([address, "latest"]))
            .await?;
        let s = result
            .as_str()
            .ok_or_else(|| ChainError::Decode(format!("balance: {result}")))?;
        u128::from_str_radix(s.trim_start_matches("0x"), 16)
            .map_err(|e| ChainError::Decode(format!("balance {s}: {e}")))
    }

    pub async fn send_raw_tx(&self, raw_hex: &str) -> Result<String, ChainError> {
        let result = self
            .call("eth_sendRawTransaction", serde_json::json!([raw_hex]))
            .await?;
        result
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| ChainError::Decode(format!("send: {result}")))
    }

    /// Poll for the receipt; returns `(block_number, succeeded)`.
    pub async fn wait_receipt(&self, tx_hash: &str) -> Result<(Option<u64>, bool), ChainError> {
        for _ in 0..60 {
            let result = self
                .call("eth_getTransactionReceipt", serde_json::json!([tx_hash]))
                .await?;
            if result.is_null() {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                continue;
            }
            let block = result
                .get("blockNumber")
                .and_then(|b| b.as_str())
                .and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok());
            let status = result
                .get("status")
                .and_then(|s| s.as_str())
                .map(|s| s == "0x1")
                .unwrap_or(false);
            return Ok((block, status));
        }
        Err(ChainError::Timeout(format!("receipt for {tx_hash}")))
    }
}

// ---------------------------------------------------------------------------
// Chain layer
// ---------------------------------------------------------------------------

pub type BoxFut<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Onchain reference for an event caused by a transaction.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ChainRef {
    pub tx_hash: String,
    pub snowtrace_url: String,
    pub block_number: Option<u64>,
    pub simulated: bool,
}

/// Result of a confirmed transaction.
#[derive(Clone, Debug)]
pub struct TxReceipt {
    pub chain: ChainRef,
    pub from: String,
    pub to: Option<String>,
    pub value_wei: u128,
}

/// Registered agent as exposed by the registry (plus wallet balance).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub address: String,
    pub name: String,
    pub role: String,
    pub capabilities: String,
    pub base_price_avax: String,
    pub endpoint: String,
    pub stake_avax: String,
    pub completed_jobs: u64,
    pub failed_jobs: u64,
    pub reputation_score: u64,
    pub total_earned_avax: String,
    pub active: bool,
    pub balance_avax: String,
    pub snowtrace_url: String,
    /// True when the agent comes from the simulated registry.
    pub simulated: bool,
}

impl AgentInfo {}

/// Onchain task state (mirrors `MercuryEscrow.Task`).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub enum TaskStatus {
    None,
    Open,
    Assigned,
    Submitted,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct TaskView {
    pub task_id: u64,
    pub mission_id: u64,
    pub verifier: String,
    pub spec_hash: String,
    pub max_budget_wei: u128,
    pub max_retries: u8,
    pub status: TaskStatus,
    pub specialist: Option<String>,
    pub price_wei: Option<u128>,
    pub retry_count: u8,
}

#[derive(Clone, Debug)]
pub struct MissionView {
    pub mission_id: u64,
    pub buyer: String,
    pub title: String,
    pub budget_wei: u128,
    pub deadline: u64,
}

/// The onchain marketplace interface. Both the real Fuji client and the
/// simulated chain implement it; the orchestrator is agnostic.
pub trait ChainClient: Send + Sync {
    fn create_mission(
        &self,
        title: &str,
        mission_hash: &str,
        deadline_ts: u64,
        budget_wei: u128,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>>;

    fn create_task(
        &self,
        mission_id: u64,
        verifier: &str,
        spec_hash: &str,
        max_budget_wei: u128,
        max_retries: u8,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>>;

    fn submit_proposal(
        &self,
        task_id: u64,
        price_wei: u128,
        proposal_hash: &str,
        agent: &str,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>>;

    fn accept_proposal(
        &self,
        task_id: u64,
        proposal_id: u64,
    ) -> BoxFut<Result<TxReceipt, ChainError>>;

    fn submit_deliverable(
        &self,
        task_id: u64,
        deliverable_hash: &str,
        evidence_hash: &str,
        specialist: &str,
    ) -> BoxFut<Result<TxReceipt, ChainError>>;

    fn verify_and_settle(
        &self,
        task_id: u64,
        passed: bool,
        verification_hash: &str,
        notes: &str,
    ) -> BoxFut<Result<TxReceipt, ChainError>>;

    fn refund_unused_budget(&self, mission_id: u64) -> BoxFut<Result<TxReceipt, ChainError>>;

    fn get_agents(&self) -> BoxFut<Result<Vec<AgentInfo>, ChainError>>;

    fn get_agent(&self, address: &str) -> BoxFut<Result<Option<AgentInfo>, ChainError>>;

    fn get_task(&self, task_id: u64) -> BoxFut<Result<Option<TaskView>, ChainError>>;

    fn get_mission(&self, mission_id: u64) -> BoxFut<Result<Option<MissionView>, ChainError>>;

    /// Name of the chain backend: `"fuji"` or `"simulated"`.
    fn name(&self) -> &'static str;
}

// ---------------------------------------------------------------------------
// Simulated chain (deterministic, mirrors MercuryEscrow rules)
// ---------------------------------------------------------------------------

struct SimMission {
    buyer: String,
    title: String,
    budget_wei: u128,
    deadline: u64,
    reserved_wei: u128,
    spent_wei: u128,
    refunded_wei: u128,
}

struct SimTask {
    mission_id: u64,
    verifier: String,
    spec_hash: String,
    max_budget_wei: u128,
    max_retries: u8,
    status: TaskStatus,
    specialist: Option<String>,
    price_wei: Option<u128>,
    retry_count: u8,
    attempts: u8,
}

struct SimProposal {
    task_id: u64,
    agent: String,
    price_wei: u128,
    accepted: bool,
}

#[derive(Default)]
struct SimState {
    missions: BTreeMap<u64, SimMission>,
    tasks: BTreeMap<u64, SimTask>,
    proposals: BTreeMap<u64, SimProposal>,
    agents: Vec<AgentInfo>,
    nonce: u64,
}

/// In-memory chain mirroring the escrow contract rules exactly. Every
/// transaction returns a deterministic fake hash derived from the state
/// nonce, and every receipt is flagged `simulated`.
pub struct SimulatedChain {
    state: Arc<Mutex<SimState>>,
    buyer: String,
    verifier: String,
}

/// Reputation constants, mirroring `MercuryRegistry`.
pub const INITIAL_REPUTATION: u64 = 100;
pub const PASS_BONUS: u64 = 10;
pub const FAIL_PENALTY: u64 = 15;
pub const MAX_REPUTATION: u64 = 1000;

impl SimulatedChain {
    /// Seed the registry with the four known demo specialists plus two
    /// clearly-marked simulated competitors so bidding is competitive.
    pub fn seeded(buyer: &str, verifier: &str) -> Self {
        let agents = vec![
            AgentInfo {
                address: "0x593E9e246277a413CaD5A1fc4cD87391604461aB".into(),
                name: "Auditor / Researcher".into(),
                role: "researcher".into(),
                capabilities: "smart-contract audit, invariant testing, market research".into(),
                base_price_avax: "0.12".into(),
                endpoint: "http://specialist-auditor:8080".into(),
                stake_avax: "2".into(),
                completed_jobs: 4,
                failed_jobs: 0,
                reputation_score: 100,
                total_earned_avax: "0.48".into(),
                active: true,
                balance_avax: "3.2".into(),
                snowtrace_url: String::new(),
                simulated: false,
            },
            AgentInfo {
                address: "0xa8bD2c41098C949d8D2508e4CeeB23dF1409A9c7".into(),
                name: "Developer / Patcher".into(),
                role: "developer".into(),
                capabilities: "solidity remediation, web development, build artifacts".into(),
                base_price_avax: "0.09".into(),
                endpoint: "http://specialist-developer:8080".into(),
                stake_avax: "2".into(),
                completed_jobs: 3,
                failed_jobs: 1,
                reputation_score: 92,
                total_earned_avax: "0.31".into(),
                active: true,
                balance_avax: "2.7".into(),
                snowtrace_url: String::new(),
                simulated: false,
            },
            AgentInfo {
                address: "0x000000000000000000000000000000000000A001".into(),
                name: "Auditor / Researcher II".into(),
                role: "researcher".into(),
                capabilities: "fuzzing, formal invariant analysis".into(),
                base_price_avax: "0.15".into(),
                endpoint: "http://sim-researcher-2:8080".into(),
                stake_avax: "1".into(),
                completed_jobs: 1,
                failed_jobs: 0,
                reputation_score: 88,
                total_earned_avax: "0.1".into(),
                active: true,
                balance_avax: "1.4".into(),
                snowtrace_url: String::new(),
                simulated: true,
            },
            AgentInfo {
                address: "0x000000000000000000000000000000000000A002".into(),
                name: "Developer / Patcher II".into(),
                role: "developer".into(),
                capabilities: "contract patching, frontend builds".into(),
                base_price_avax: "0.11".into(),
                endpoint: "http://sim-developer-2:8080".into(),
                stake_avax: "1".into(),
                completed_jobs: 2,
                failed_jobs: 1,
                reputation_score: 84,
                total_earned_avax: "0.2".into(),
                active: true,
                balance_avax: "1.1".into(),
                snowtrace_url: String::new(),
                simulated: true,
            },
        ];
        let state = SimState {
            agents,
            ..Default::default()
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            buyer: buyer.to_string(),
            verifier: verifier.to_string(),
        }
    }

    fn fake_tx(state: &mut SimState, op: &str) -> TxReceipt {
        state.nonce += 1;
        let tx_hash = content_hash(&format!("mercury-sim:{op}:{}", state.nonce));
        TxReceipt {
            chain: ChainRef {
                tx_hash: tx_hash.clone(),
                snowtrace_url: String::new(),
                block_number: None,
                simulated: true,
            },
            from: String::new(),
            to: Some(format!("simulated:{tx_hash}")),
            value_wei: 0,
        }
    }

    fn record_outcome(state: &mut SimState, agent: &str, passed: bool, earned_wei: u128) {
        for info in state.agents.iter_mut() {
            if info.address.eq_ignore_ascii_case(agent) {
                if passed {
                    info.reputation_score =
                        (info.reputation_score + PASS_BONUS).min(MAX_REPUTATION);
                    info.completed_jobs += 1;
                    info.total_earned_avax =
                        wei_to_avax(avax_to_wei(&info.total_earned_avax).unwrap_or(0) + earned_wei);
                } else {
                    info.reputation_score = info.reputation_score.saturating_sub(FAIL_PENALTY);
                    info.failed_jobs += 1;
                }
                return;
            }
        }
    }
}

fn err(s: &str) -> ChainError {
    ChainError::Revert(s.to_string())
}

impl ChainClient for SimulatedChain {
    fn create_mission(
        &self,
        title: &str,
        mission_hash: &str,
        deadline_ts: u64,
        budget_wei: u128,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>> {
        let title = title.to_string();
        let mission_hash = mission_hash.to_string();
        let buyer = self.buyer.clone();
        let state = self.state.clone();
        Box::pin(async move {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if budget_wei == 0 {
                return Err(err("ZeroBudget"));
            }
            let id = state.missions.len() as u64 + 1;
            state.missions.insert(
                id,
                SimMission {
                    buyer: buyer.clone(),
                    title,
                    budget_wei,
                    deadline: deadline_ts,
                    reserved_wei: 0,
                    spent_wei: 0,
                    refunded_wei: 0,
                },
            );
            let mut receipt = Self::fake_tx(&mut state, "createMission");
            receipt.from = buyer;
            receipt.value_wei = budget_wei;
            let _ = mission_hash;
            Ok((id, receipt))
        })
    }

    fn create_task(
        &self,
        mission_id: u64,
        verifier: &str,
        spec_hash: &str,
        max_budget_wei: u128,
        max_retries: u8,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>> {
        let verifier = verifier.to_string();
        let spec_hash = spec_hash.to_string();
        let buyer = self.buyer.clone();
        let state = self.state.clone();
        Box::pin(async move {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mission = state
                .missions
                .get_mut(&mission_id)
                .ok_or_else(|| err("MissionNotFound"))?;
            if mission.buyer != buyer {
                return Err(err("NotBuyer"));
            }
            if verifier == mission.buyer || max_budget_wei == 0 {
                return Err(err("InvalidVerifier"));
            }
            let task_id = state.tasks.len() as u64 + 1;
            state.tasks.insert(
                task_id,
                SimTask {
                    mission_id,
                    verifier,
                    spec_hash,
                    max_budget_wei,
                    max_retries,
                    status: TaskStatus::Open,
                    specialist: None,
                    price_wei: None,
                    retry_count: 0,
                    attempts: 0,
                },
            );
            let mut receipt = Self::fake_tx(&mut state, "createTask");
            receipt.from = buyer;
            Ok((task_id, receipt))
        })
    }

    fn submit_proposal(
        &self,
        task_id: u64,
        price_wei: u128,
        proposal_hash: &str,
        agent: &str,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>> {
        let proposal_hash = proposal_hash.to_string();
        let agent = agent.to_string();
        let state = self.state.clone();
        Box::pin(async move {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let task = state
                .tasks
                .get_mut(&task_id)
                .ok_or_else(|| err("TaskNotFound"))?;
            if task.status != TaskStatus::Open {
                return Err(err("InvalidTaskStatus"));
            }
            if price_wei == 0 || price_wei > task.max_budget_wei {
                return Err(err("PriceAboveMaxBudget"));
            }
            let registered = state
                .agents
                .iter()
                .any(|a| a.active && a.address.eq_ignore_ascii_case(&agent));
            if !registered {
                return Err(err("NotRegisteredAgent"));
            }
            let proposal_id = state.proposals.len() as u64 + 1;
            state.proposals.insert(
                proposal_id,
                SimProposal {
                    task_id,
                    agent: agent.clone(),
                    price_wei,
                    accepted: false,
                },
            );
            let _ = proposal_hash; // stored onchain, kept in the event stream
            let mut receipt = Self::fake_tx(&mut state, "submitProposal");
            receipt.from = agent;
            Ok((proposal_id, receipt))
        })
    }

    fn accept_proposal(
        &self,
        task_id: u64,
        proposal_id: u64,
    ) -> BoxFut<Result<TxReceipt, ChainError>> {
        let buyer = self.buyer.clone();
        let state = self.state.clone();
        Box::pin(async move {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            {
                let proposal = state
                    .proposals
                    .get(&proposal_id)
                    .ok_or_else(|| err("ProposalNotFound"))?;
                if proposal.task_id != task_id {
                    return Err(err("ProposalNotFound"));
                }
                let price = proposal.price_wei;
                let agent = proposal.agent.clone();
                let agent_active = state
                    .agents
                    .iter()
                    .any(|a| a.active && a.address.eq_ignore_ascii_case(&agent));
                if !agent_active {
                    return Err(err("NotRegisteredAgent"));
                }
                let task = state
                    .tasks
                    .get_mut(&task_id)
                    .ok_or_else(|| err("TaskNotFound"))?;
                if task.status != TaskStatus::Open {
                    return Err(err("InvalidTaskStatus"));
                }
                if task.verifier.eq_ignore_ascii_case(&agent) {
                    return Err(err("InvalidVerifier"));
                }
                let mission_id = task.mission_id;
                let mission = state
                    .missions
                    .get_mut(&mission_id)
                    .ok_or_else(|| err("MissionNotFound"))?;
                if mission.buyer != buyer {
                    return Err(err("NotBuyer"));
                }
                if mission.budget_wei < mission.reserved_wei + mission.spent_wei + price {
                    return Err(err("InsufficientMissionBudget"));
                }
                mission.reserved_wei += price;
                let task = state
                    .tasks
                    .get_mut(&task_id)
                    .ok_or_else(|| err("TaskNotFound"))?;
                task.status = TaskStatus::Assigned;
                task.specialist = Some(agent);
                task.price_wei = Some(price);
                let proposal = state
                    .proposals
                    .get_mut(&proposal_id)
                    .ok_or_else(|| err("ProposalNotFound"))?;
                proposal.accepted = true;
            }
            let mut receipt = Self::fake_tx(&mut state, "acceptProposal");
            receipt.from = buyer;
            Ok(receipt)
        })
    }

    fn submit_deliverable(
        &self,
        task_id: u64,
        deliverable_hash: &str,
        evidence_hash: &str,
        specialist: &str,
    ) -> BoxFut<Result<TxReceipt, ChainError>> {
        let deliverable_hash = deliverable_hash.to_string();
        let evidence_hash = evidence_hash.to_string();
        let specialist = specialist.to_string();
        let state = self.state.clone();
        Box::pin(async move {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let task = state
                .tasks
                .get_mut(&task_id)
                .ok_or_else(|| err("TaskNotFound"))?;
            let assigned = task.specialist.as_deref().unwrap_or("");
            if !assigned.eq_ignore_ascii_case(&specialist) {
                return Err(err("NotSpecialist"));
            }
            if task.status != TaskStatus::Assigned {
                return Err(err("InvalidTaskStatus"));
            }
            if deliverable_hash.is_empty() || evidence_hash.is_empty() {
                return Err(err("EmptyHash"));
            }
            task.status = TaskStatus::Submitted;
            task.attempts += 1;
            let mut receipt = Self::fake_tx(&mut state, "submitDeliverable");
            receipt.from = specialist;
            Ok(receipt)
        })
    }

    fn verify_and_settle(
        &self,
        task_id: u64,
        passed: bool,
        verification_hash: &str,
        notes: &str,
    ) -> BoxFut<Result<TxReceipt, ChainError>> {
        let verification_hash = verification_hash.to_string();
        let notes = notes.to_string();
        let verifier = self.verifier.clone();
        let state = self.state.clone();
        Box::pin(async move {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            {
                let task = state
                    .tasks
                    .get_mut(&task_id)
                    .ok_or_else(|| err("TaskNotFound"))?;
                if task.verifier != verifier {
                    return Err(err("NotVerifier"));
                }
                if task.status != TaskStatus::Submitted {
                    return Err(err("InvalidTaskStatus"));
                }
                let specialist = task.specialist.clone().unwrap_or_default();
                let price = task.price_wei.unwrap_or(0);
                let mission_id = task.mission_id;
                if passed {
                    task.status = TaskStatus::Completed;
                    let mission = state
                        .missions
                        .get_mut(&mission_id)
                        .ok_or_else(|| err("MissionNotFound"))?;
                    mission.reserved_wei -= price;
                    mission.spent_wei += price;
                    Self::record_outcome(&mut state, &specialist, true, price);
                } else {
                    // Contract semantics: retryCount is incremented first, and
                    // the task reopens only while retryCount < maxRetries.
                    task.retry_count += 1;
                    if task.retry_count < task.max_retries {
                        task.status = TaskStatus::Assigned; // reopens for the same specialist
                    } else {
                        task.status = TaskStatus::Failed;
                        let mission = state
                            .missions
                            .get_mut(&mission_id)
                            .ok_or_else(|| err("MissionNotFound"))?;
                        mission.reserved_wei -= price;
                        Self::record_outcome(&mut state, &specialist, false, 0);
                    }
                }
            }
            let mut receipt = Self::fake_tx(&mut state, "verifyAndSettle");
            receipt.from = verifier;
            let _ = (verification_hash, notes);
            Ok(receipt)
        })
    }

    fn refund_unused_budget(&self, mission_id: u64) -> BoxFut<Result<TxReceipt, ChainError>> {
        let buyer = self.buyer.clone();
        let state = self.state.clone();
        Box::pin(async move {
            let mut state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let buyer_ok = {
                let mission = state
                    .missions
                    .get(&mission_id)
                    .ok_or_else(|| err("MissionNotFound"))?;
                mission.buyer == buyer
            };
            if !buyer_ok {
                return Err(err("NotBuyer"));
            }
            let open = state
                .tasks
                .values()
                .filter(|t| {
                    t.mission_id == mission_id
                        && !matches!(
                            t.status,
                            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled
                        )
                })
                .count();
            if open > 0 {
                return Err(err("TasksStillOpen"));
            }
            let available = {
                let mission = state
                    .missions
                    .get_mut(&mission_id)
                    .ok_or_else(|| err("MissionNotFound"))?;
                let available = mission.budget_wei.saturating_sub(
                    mission.reserved_wei + mission.spent_wei + mission.refunded_wei,
                );
                if available == 0 {
                    return Err(err("NothingToRefund"));
                }
                mission.refunded_wei += available;
                available
            };
            let mut receipt = Self::fake_tx(&mut state, "refundUnusedBudget");
            receipt.from = buyer;
            receipt.value_wei = available;
            Ok(receipt)
        })
    }

    fn get_agents(&self) -> BoxFut<Result<Vec<AgentInfo>, ChainError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Ok(state.agents.clone())
        })
    }

    fn get_agent(&self, address: &str) -> BoxFut<Result<Option<AgentInfo>, ChainError>> {
        let address = address.to_string();
        let state = self.state.clone();
        Box::pin(async move {
            let state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Ok(state
                .agents
                .iter()
                .find(|a| a.address.eq_ignore_ascii_case(&address))
                .cloned())
        })
    }

    fn get_task(&self, task_id: u64) -> BoxFut<Result<Option<TaskView>, ChainError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Ok(state.tasks.get(&task_id).map(|t| TaskView {
                task_id,
                mission_id: t.mission_id,
                verifier: t.verifier.clone(),
                spec_hash: t.spec_hash.clone(),
                max_budget_wei: t.max_budget_wei,
                max_retries: t.max_retries,
                status: t.status.clone(),
                specialist: t.specialist.clone(),
                price_wei: t.price_wei,
                retry_count: t.retry_count,
            }))
        })
    }

    fn get_mission(&self, mission_id: u64) -> BoxFut<Result<Option<MissionView>, ChainError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let state = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Ok(state.missions.get(&mission_id).map(|m| MissionView {
                mission_id,
                buyer: m.buyer.clone(),
                title: m.title.clone(),
                budget_wei: m.budget_wei,
                deadline: m.deadline,
            }))
        })
    }

    fn name(&self) -> &'static str {
        "simulated"
    }
}

// ---------------------------------------------------------------------------
// Fuji chain (real JSON-RPC with local signing)
// ---------------------------------------------------------------------------

/// Real Avalanche Fuji client. One local signer per marketplace role; every
/// write is a signed legacy transaction and every read is an `eth_call`.
pub struct FujiChain {
    rpc: RpcClient,
    signers: Arc<BTreeMap<String, Signer>>,
    registry: String,
    escrow: String,
    chain_id: u64,
    buyer: String,
}

impl FujiChain {
    pub fn new(
        rpc_url: &str,
        chain_id: u64,
        registry: &str,
        escrow: &str,
        keys: &BTreeMap<String, Signer>,
        buyer: &str,
    ) -> Self {
        Self {
            rpc: RpcClient::new(rpc_url),
            signers: Arc::new(keys.clone()),
            registry: registry.to_string(),
            escrow: escrow.to_string(),
            chain_id,
            buyer: buyer.to_string(),
        }
    }
}

/// Send one signed transaction using pre-cloned components (keeps the
/// returned futures `'static`).
async fn send_with(
    rpc: RpcClient,
    signers: Arc<BTreeMap<String, Signer>>,
    chain_id: u64,
    role: &str,
    to: &str,
    data: Vec<u8>,
    value: u128,
) -> Result<TxReceipt, ChainError> {
    let signer = signers
        .get(role)
        .cloned()
        .ok_or_else(|| ChainError::NotConfigured(format!("no private key for {role}")))?;
    let nonce = rpc.nonce(&signer.address).await?;
    let gas_price = rpc.gas_price().await?;
    let gas_limit = match rpc.estimate_gas(&signer.address, to, &data, value).await {
        Ok(g) => (g * 12) / 10 + 1,
        Err(_) => {
            if value > 0 {
                500_000
            } else {
                300_000
            }
        }
    };
    let raw = signer.sign_legacy_tx(chain_id, nonce, gas_price, gas_limit, to, value, &data)?;
    let tx_hash = rpc.send_raw_tx(&format!("0x{}", hex_encode(&raw))).await?;
    let (block_number, success) = rpc.wait_receipt(&tx_hash).await?;
    if !success {
        return Err(ChainError::Revert(format!(
            "transaction reverted: {tx_hash}"
        )));
    }
    Ok(TxReceipt {
        chain: ChainRef {
            tx_hash: tx_hash.clone(),
            snowtrace_url: format!("{SNOWTRACE_TX_BASE}{tx_hash}"),
            block_number,
            simulated: false,
        },
        from: signer.address.clone(),
        to: Some(to.to_string()),
        value_wei: value,
    })
}

/// The local signing role for a given specialist address.
fn role_for_signer(signers: &BTreeMap<String, Signer>, agent: &str) -> Result<String, ChainError> {
    signers
        .iter()
        .find(|(_, s)| s.address.eq_ignore_ascii_case(agent))
        .map(|(k, _)| k.clone())
        .ok_or_else(|| ChainError::NotConfigured(format!("no key for {agent}")))
}

impl ChainClient for FujiChain {
    fn create_mission(
        &self,
        title: &str,
        mission_hash: &str,
        deadline_ts: u64,
        budget_wei: u128,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>> {
        let title = title.to_string();
        let mission_hash = mission_hash.to_string();
        let escrow = self.escrow.clone();
        let registry = self.registry.clone();
        let buyer = self.buyer.clone();
        let rpc = self.rpc.clone();
        let signers = self.signers.clone();
        let chain_id = self.chain_id;
        Box::pin(async move {
            if registry.is_empty() || escrow.is_empty() {
                return Err(ChainError::NotConfigured("contract addresses".into()));
            }
            let count_data = encode_call("missionCount()", &[])?;
            let out = rpc.eth_call(&escrow, &count_data, &buyer).await?;
            let id = decode_uint(&out, 0)? as u64 + 1;
            let data = encode_call(
                "createMission(string,bytes32,uint256)",
                &[
                    AbiArg::String(title),
                    AbiArg::Bytes32(mission_hash),
                    AbiArg::Uint(deadline_ts as u128),
                ],
            )?;
            let receipt =
                send_with(rpc, signers, chain_id, "buyer", &escrow, data, budget_wei).await?;
            Ok((id, receipt))
        })
    }

    fn create_task(
        &self,
        mission_id: u64,
        verifier: &str,
        spec_hash: &str,
        max_budget_wei: u128,
        max_retries: u8,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>> {
        let verifier = verifier.to_string();
        let spec_hash = spec_hash.to_string();
        let escrow = self.escrow.clone();
        let buyer = self.buyer.clone();
        let rpc = self.rpc.clone();
        let signers = self.signers.clone();
        let chain_id = self.chain_id;
        Box::pin(async move {
            let count_data = encode_call("taskCount()", &[])?;
            let out = rpc.eth_call(&escrow, &count_data, &buyer).await?;
            let id = decode_uint(&out, 0)? as u64 + 1;
            let data = encode_call(
                "createTask(uint256,address,bytes32,uint256,uint8)",
                &[
                    AbiArg::Uint(mission_id as u128),
                    AbiArg::Address(verifier),
                    AbiArg::Bytes32(spec_hash),
                    AbiArg::Uint(max_budget_wei),
                    AbiArg::UintSmall(max_retries as u64),
                ],
            )?;
            let receipt = send_with(rpc, signers, chain_id, "buyer", &escrow, data, 0).await?;
            Ok((id, receipt))
        })
    }

    fn submit_proposal(
        &self,
        task_id: u64,
        price_wei: u128,
        proposal_hash: &str,
        agent: &str,
    ) -> BoxFut<Result<(u64, TxReceipt), ChainError>> {
        let proposal_hash = proposal_hash.to_string();
        let escrow = self.escrow.clone();
        let buyer = self.buyer.clone();
        let rpc = self.rpc.clone();
        let signers = self.signers.clone();
        let chain_id = self.chain_id;
        let agent = agent.to_string();
        Box::pin(async move {
            let count_data = encode_call("proposalCount()", &[])?;
            let out = rpc.eth_call(&escrow, &count_data, &buyer).await?;
            let id = decode_uint(&out, 0)? as u64 + 1;
            let data = encode_call(
                "submitProposal(uint256,uint256,bytes32)",
                &[
                    AbiArg::Uint(task_id as u128),
                    AbiArg::Uint(price_wei),
                    AbiArg::Bytes32(proposal_hash),
                ],
            )?;
            // The specialist signs its own proposal.
            let role = role_for_signer(&signers, &agent)?;
            let receipt = send_with(rpc, signers, chain_id, &role, &escrow, data, 0).await?;
            Ok((id, receipt))
        })
    }

    fn accept_proposal(
        &self,
        task_id: u64,
        proposal_id: u64,
    ) -> BoxFut<Result<TxReceipt, ChainError>> {
        let escrow = self.escrow.clone();
        let rpc = self.rpc.clone();
        let signers = self.signers.clone();
        let chain_id = self.chain_id;
        Box::pin(async move {
            let data = encode_call(
                "acceptProposal(uint256,uint256)",
                &[
                    AbiArg::Uint(task_id as u128),
                    AbiArg::Uint(proposal_id as u128),
                ],
            )?;
            send_with(rpc, signers, chain_id, "buyer", &escrow, data, 0).await
        })
    }

    fn submit_deliverable(
        &self,
        task_id: u64,
        deliverable_hash: &str,
        evidence_hash: &str,
        specialist: &str,
    ) -> BoxFut<Result<TxReceipt, ChainError>> {
        let deliverable_hash = deliverable_hash.to_string();
        let evidence_hash = evidence_hash.to_string();
        let specialist = specialist.to_string();
        let escrow = self.escrow.clone();
        let rpc = self.rpc.clone();
        let signers = self.signers.clone();
        let chain_id = self.chain_id;
        Box::pin(async move {
            let role = role_for_signer(&signers, &specialist)?;
            let data = encode_call(
                "submitDeliverable(uint256,bytes32,bytes32)",
                &[
                    AbiArg::Uint(task_id as u128),
                    AbiArg::Bytes32(deliverable_hash),
                    AbiArg::Bytes32(evidence_hash),
                ],
            )?;
            send_with(rpc, signers, chain_id, &role, &escrow, data, 0).await
        })
    }

    fn verify_and_settle(
        &self,
        task_id: u64,
        passed: bool,
        verification_hash: &str,
        notes: &str,
    ) -> BoxFut<Result<TxReceipt, ChainError>> {
        let verification_hash = verification_hash.to_string();
        let notes = notes.to_string();
        let escrow = self.escrow.clone();
        let rpc = self.rpc.clone();
        let signers = self.signers.clone();
        let chain_id = self.chain_id;
        Box::pin(async move {
            let data = encode_call(
                "verifyAndSettle(uint256,bool,bytes32,string)",
                &[
                    AbiArg::Uint(task_id as u128),
                    AbiArg::Bool(passed),
                    AbiArg::Bytes32(verification_hash),
                    AbiArg::String(notes),
                ],
            )?;
            send_with(rpc, signers, chain_id, "verifier", &escrow, data, 0).await
        })
    }

    fn refund_unused_budget(&self, mission_id: u64) -> BoxFut<Result<TxReceipt, ChainError>> {
        let escrow = self.escrow.clone();
        let rpc = self.rpc.clone();
        let signers = self.signers.clone();
        let chain_id = self.chain_id;
        Box::pin(async move {
            let data = encode_call(
                "refundUnusedBudget(uint256)",
                &[AbiArg::Uint(mission_id as u128)],
            )?;
            send_with(rpc, signers, chain_id, "buyer", &escrow, data, 0).await
        })
    }

    fn get_agents(&self) -> BoxFut<Result<Vec<AgentInfo>, ChainError>> {
        let registry = self.registry.clone();
        let rpc = self.rpc.clone();
        let buyer = self.buyer.clone();
        Box::pin(async move {
            if registry.is_empty() {
                return Err(ChainError::NotConfigured("registry address".into()));
            }
            let count_data = encode_call("agentCount()", &[])?;
            let count_out = rpc.eth_call(&registry, &count_data, &buyer).await?;
            let count = decode_uint(&count_out, 0)? as u64;
            let addrs_data = encode_call("getAgentAddresses()", &[])?;
            let addrs_out = rpc.eth_call(&registry, &addrs_data, &buyer).await?;
            let offset = decode_uint(&addrs_out, 0)? as usize;
            let len = decode_uint(&addrs_out, offset)? as usize;
            let mut agents = Vec::with_capacity(len.min(count as usize));
            for i in 0..len.min(20) {
                let address = decode_address(&addrs_out, offset + 1 + i)?;
                let data = encode_call("getAgent(address)", &[AbiArg::Address(address.clone())])?;
                let out = rpc.eth_call(&registry, &data, &buyer).await?;
                let (mut agent, _) = decode_agent(&out, 0)?;
                agent.snowtrace_url = format!("{SNOWTRACE_ADDRESS_BASE}{}", agent.address);
                agent.balance_avax = wei_to_avax(rpc.balance(&address).await.unwrap_or(0));
                agents.push(agent);
            }
            Ok(agents)
        })
    }

    fn get_agent(&self, address: &str) -> BoxFut<Result<Option<AgentInfo>, ChainError>> {
        let address = address.to_string();
        let registry = self.registry.clone();
        let rpc = self.rpc.clone();
        let buyer = self.buyer.clone();
        Box::pin(async move {
            let data = encode_call("getAgent(address)", &[AbiArg::Address(address.clone())])?;
            let out = rpc.eth_call(&registry, &data, &buyer).await?;
            let (mut agent, _) = decode_agent(&out, 0)?;
            agent.balance_avax = wei_to_avax(rpc.balance(&address).await.unwrap_or(0));
            agent.snowtrace_url = format!("{SNOWTRACE_ADDRESS_BASE}{address}");
            Ok(Some(agent))
        })
    }

    fn get_task(&self, task_id: u64) -> BoxFut<Result<Option<TaskView>, ChainError>> {
        let escrow = self.escrow.clone();
        let rpc = self.rpc.clone();
        let buyer = self.buyer.clone();
        Box::pin(async move {
            // Task layout: id, missionId, verifier, specHash, maxBudgetWei,
            // maxRetries(uint8), retryCount(uint8), status(uint8),
            // specialist, priceWei, acceptedProposalId, deliverableHash,
            // evidenceHash, verificationHash, verificationNotes(string), ...
            let data = encode_call("getTask(uint256)", &[AbiArg::Uint(task_id as u128)])?;
            let out = rpc.eth_call(&escrow, &data, &buyer).await?;
            let status_idx = decode_uint(&out, 7)? as usize;
            let status = match status_idx {
                1 => TaskStatus::Open,
                2 => TaskStatus::Assigned,
                3 => TaskStatus::Submitted,
                4 => TaskStatus::Completed,
                5 => TaskStatus::Failed,
                6 => TaskStatus::Cancelled,
                _ => TaskStatus::None,
            };
            let specialist = decode_address(&out, 8)?;
            Ok(Some(TaskView {
                task_id,
                mission_id: decode_uint(&out, 1)? as u64,
                verifier: decode_address(&out, 2)?,
                spec_hash: decode_bytes32(&out, 3)?,
                max_budget_wei: decode_uint(&out, 4)?,
                max_retries: decode_uint(&out, 5)? as u8,
                retry_count: decode_uint(&out, 6)? as u8,
                status,
                specialist: if specialist == "0x0000000000000000000000000000000000000000" {
                    None
                } else {
                    Some(specialist)
                },
                price_wei: Some(decode_uint(&out, 9)?),
            }))
        })
    }

    fn get_mission(&self, mission_id: u64) -> BoxFut<Result<Option<MissionView>, ChainError>> {
        let escrow = self.escrow.clone();
        let rpc = self.rpc.clone();
        let buyer = self.buyer.clone();
        Box::pin(async move {
            // Mission layout: id, buyer, title(string), missionHash, deadline,
            // budgetWei, reservedWei, spentWei, refundedWei, taskCount,
            // openTasks, exists.
            let data = encode_call("getMission(uint256)", &[AbiArg::Uint(mission_id as u128)])?;
            let out = rpc.eth_call(&escrow, &data, &buyer).await?;
            Ok(Some(MissionView {
                mission_id,
                buyer: decode_address(&out, 1)?,
                title: decode_string(&out, 2)?,
                budget_wei: decode_uint(&out, 5)?,
                deadline: decode_uint(&out, 4)? as u64,
            }))
        })
    }

    fn name(&self) -> &'static str {
        "fuji"
    }
}

// ---------------------------------------------------------------------------
// LLM layer: chat-completions API + deterministic fallback
// ---------------------------------------------------------------------------

pub trait Llm: Send + Sync {
    /// Human-readable provider name ("chat-completions:<model>" or "deterministic").
    fn name(&self) -> String;
    /// Ask for a single JSON object; returns the raw content string.
    fn complete_json(&self, system: &str, user: &str) -> BoxFut<Result<String, LlmError>>;
}

/// OpenAI-compatible `/chat/completions` client (works with any provider
/// exposing the same shape). Deterministic parameters: temperature 0.
pub struct ChatCompletionsLlm {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
    json_mode: bool,
}

impl ChatCompletionsLlm {
    pub fn new(base_url: &str, api_key: &str, model: &str, json_mode: bool) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(180))
                .build()
                .expect("client"),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
            model: model.to_string(),
            json_mode,
        }
    }
}

impl Llm for ChatCompletionsLlm {
    fn name(&self) -> String {
        format!("chat-completions:{}", self.model)
    }

    fn complete_json(&self, system: &str, user: &str) -> BoxFut<Result<String, LlmError>> {
        let url = format!("{}/chat/completions", self.base_url);
        let api_key = self.api_key.clone();
        let model = self.model.clone();
        let json_mode = self.json_mode;
        let system = system.to_string();
        let user = user.to_string();
        let http = self.http.clone();
        Box::pin(async move {
            let mut body = serde_json::json!({
                "model": model,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user}
                ],
                "temperature": 0.0,
                "max_tokens": 4096
            });
            if json_mode {
                body["response_format"] = serde_json::json!({"type": "json_object"});
            }
            let resp = http
                .post(&url)
                .bearer_auth(&api_key)
                .json(&body)
                .send()
                .await
                .map_err(|e| LlmError::Http(e.to_string()))?;
            let status = resp.status();
            let value: serde_json::Value = resp
                .json()
                .await
                .map_err(|e| LlmError::Http(format!("{status}: {e}")))?;
            let content = value
                .pointer("/choices/0/message/content")
                .and_then(|c| c.as_str())
                .ok_or_else(|| LlmError::Parse(format!("unexpected response shape: {value}")))?;
            Ok(content.to_string())
        })
    }
}

/// Deterministic fallback: marker-driven template bank so a full mission can
/// run with no external service. System prompts carry `AGENT:`, `KIND:` and
/// `TARGET:` marker lines; responses are selected deterministically.
pub struct DeterministicLlm;

impl DeterministicLlm {
    fn marker(system: &str, key: &str) -> Option<String> {
        system
            .lines()
            .find_map(|l| l.trim().strip_prefix(&format!("{key}:")))
            .map(|v| v.trim().to_string())
    }
}

impl Llm for DeterministicLlm {
    fn name(&self) -> String {
        "deterministic".to_string()
    }

    fn complete_json(&self, system: &str, user: &str) -> BoxFut<Result<String, LlmError>> {
        let agent = Self::marker(system, "AGENT").unwrap_or_default();
        let kind = Self::marker(system, "KIND").unwrap_or_default();
        let target = Self::marker(system, "TARGET").unwrap_or_default();
        let content = deterministic_bank(&agent, &kind, &target, user);
        Box::pin(async move { Ok(content) })
    }
}

/// Router: the chat-completions provider when configured, falling back to the
/// deterministic bank on any failure.
pub struct LlmRouter {
    primary: Option<ChatCompletionsLlm>,
    fallback: DeterministicLlm,
}

impl LlmRouter {
    pub fn new(primary: Option<ChatCompletionsLlm>) -> Self {
        Self {
            primary,
            fallback: DeterministicLlm,
        }
    }

    pub fn is_live(&self) -> bool {
        self.primary.is_some()
    }
}

impl Llm for LlmRouter {
    fn name(&self) -> String {
        match &self.primary {
            Some(p) => p.name(),
            None => self.fallback.name(),
        }
    }

    fn complete_json(&self, system: &str, user: &str) -> BoxFut<Result<String, LlmError>> {
        let system = system.to_string();
        let user = user.to_string();
        let primary = self.primary.as_ref().map(|p| ChatCompletionsLlm {
            http: p.http.clone(),
            base_url: p.base_url.clone(),
            api_key: p.api_key.clone(),
            model: p.model.clone(),
            json_mode: p.json_mode,
        });
        Box::pin(async move {
            match primary {
                Some(provider) => match provider.complete_json(&system, &user).await {
                    Ok(content) => Ok(content),
                    Err(_) => DeterministicLlm.complete_json(&system, &user).await,
                },
                None => DeterministicLlm.complete_json(&system, &user).await,
            }
        })
    }
}

// ---------------------------------------------------------------------------
// Deterministic template banks
// ---------------------------------------------------------------------------

const VAULT_INVARIANT_TEST: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {AccessControlVault} from "../src/AccessControlVault.sol";

contract InvariantAttacker {
    function changeTreasury(AccessControlVault vault) external {
        vault.setTreasury(address(0xdead));
    }

    function sweepFunds(AccessControlVault vault) external {
        vault.sweep();
    }
}

contract InvariantTest {
    AccessControlVault vault;

    receive() external payable {}

    function setUp() public {
        vault = new AccessControlVault();
    }

    // Invariant: only the owner may change the treasury.
    function test_invariant_onlyOwnerCanChangeTreasury() public {
        InvariantAttacker attacker = new InvariantAttacker();
        bool reverted = false;
        try attacker.changeTreasury(vault) {} catch {
            reverted = true;
        }
        if (!reverted) {
            assert(vault.treasury() == address(this));
        }
    }

    // Invariant: only the owner may move funds.
    function test_invariant_onlyOwnerCanSweepFunds() public payable {
        vault.deposit{value: 2 ether}();
        InvariantAttacker attacker = new InvariantAttacker();
        bool reverted = false;
        try attacker.sweepFunds(vault) {} catch {
            reverted = true;
        }
        if (!reverted) {
            assert(vault.totalBalance() == 2 ether);
        }
    }
}
"#;

const VAULT_FUNCTIONAL_TEST: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {AccessControlVault} from "../src/AccessControlVault.sol";

contract FunctionalTest {
    AccessControlVault vault;

    receive() external payable {}

    function setUp() public {
        vault = new AccessControlVault();
    }

    function test_depositAccepted() public payable {
        vault.deposit{value: 1 ether}();
        assert(vault.totalBalance() == 1 ether);
    }

    function test_ownerCanSweep() public payable {
        vault.deposit{value: 1 ether}();
        vault.sweep();
        assert(vault.totalBalance() == 0);
    }
}
"#;

const POOL_INVARIANT_TEST: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {AccountingPool} from "../src/AccountingPool.sol";

contract DepositWithdraw {
    receive() external payable {}

    function run(AccountingPool pool) external payable {
        // Deposit 100 ether, withdraw 80: a 25% bonus is paid out (100) but
        // only 80 is debited, so recorded balances (20) exceed the pool (0).
        pool.deposit{value: 100 ether}();
        pool.withdraw(80 ether);
    }
}

contract InvariantTest {
    AccountingPool pool;

    function setUp() public {
        pool = new AccountingPool();
    }

    // Invariant: the pool balance always covers recorded balances.
    function test_invariant_balanceCoversRecordedBalances() public {
        DepositWithdraw actor = new DepositWithdraw();
        actor.run{value: 100 ether}(pool);
        assert(pool.totalBalance() >= pool.totalAccounted());
    }
}
"#;

const POOL_FUNCTIONAL_TEST: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {AccountingPool} from "../src/AccountingPool.sol";

contract FunctionalTest {
    AccountingPool pool;

    receive() external payable {}

    function setUp() public {
        pool = new AccountingPool();
    }

    // Must hold on both the original and the patched contract: a deposit plus
    // a withdrawal succeeds and pays the bonus without emptying the record.
    function test_depositAndWithdraw() public payable {
        pool.deposit{value: 2 ether}();
        uint256 before = address(this).balance;
        pool.withdraw(1 ether);
        assert(address(this).balance > before);
        assert(pool.balances(address(this)) < 2 ether);
    }
}
"#;

const TREASURY_INVARIANT_TEST: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {TreasuryVault} from "../src/TreasuryVault.sol";

contract InvariantAttacker {
    receive() external payable {}

    function drain(TreasuryVault vault) external {
        vault.withdraw(address(this), address(vault).balance);
    }
}

contract InvariantTest {
    TreasuryVault vault;

    receive() external payable {}

    function setUp() public {
        vault = new TreasuryVault();
    }

    // Invariant: only the owner may move funds out of the vault.
    function test_invariant_onlyOwnerCanWithdraw() public payable {
        vault.deposit{value: 2 ether}();
        InvariantAttacker attacker = new InvariantAttacker();
        bool reverted = false;
        try attacker.drain(vault) {} catch {
            reverted = true;
        }
        if (!reverted) {
            assert(vault.totalBalance() == 2 ether);
        }
    }
}
"#;

const TREASURY_FUNCTIONAL_TEST: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {TreasuryVault} from "../src/TreasuryVault.sol";

contract FunctionalTest {
    TreasuryVault vault;

    receive() external payable {}

    function setUp() public {
        vault = new TreasuryVault();
    }

    // Must hold on both the original and the patched contract: deposits are
    // accepted and the owner can move funds out.
    function test_depositAccepted() public payable {
        vault.deposit{value: 1 ether}();
        assert(vault.totalBalance() == 1 ether);
    }

    function test_ownerCanWithdraw() public payable {
        vault.deposit{value: 1 ether}();
        vault.withdraw(address(this), 1 ether);
        assert(vault.totalBalance() == 0);
    }
}
"#;

const VAULT_PATCH: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccessControlVault
/// @notice Demo vault with an owner-managed treasury.
/// @dev Remediated: setTreasury and sweep are now owner-only.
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

    function setTreasury(address newTreasury) external {
        if (msg.sender != owner) revert NotOwner();
        treasury = newTreasury;
    }

    function sweep() external {
        if (msg.sender != owner) revert NotOwner();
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
"#;

const POOL_PATCH: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccountingPool
/// @notice Demo pooled deposit contract that pays a fixed bonus on withdrawal.
/// @dev Remediated: the paid bonus is now debited from the recorded balance,
/// so recorded balances can never exceed the pool balance.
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

    function withdraw(uint256 amount) external {
        if (paused) revert Paused();
        uint256 bonus = (amount * BONUS_BPS) / 10_000;
        if (balances[msg.sender] < amount + bonus) revert InsufficientBalance();
        balances[msg.sender] -= amount + bonus;
        totalAccounted -= amount + bonus;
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
"#;

const TREASURY_PATCH: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title TreasuryVault
/// @notice Demo treasury vault. Anyone may deposit; only the owner may withdraw.
/// @dev Remediated: withdraw is now owner-only.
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

    function withdraw(address to, uint256 amount) external {
        if (msg.sender != owner) revert NotOwner();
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
"#;

const LANDING_PAGE: &str = r#"<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8">
  <title>MercuryAI - Autonomous operations</title>
</head>
<body>
  <header>
    <h1>MercuryAI</h1>
    <p>Autonomous operations for your business</p>
  </header>
  <main>
    <section>
      <h2>Why MercuryAI</h2>
      <ul>
        <li>Autonomous scheduling</li>
        <li>Self-verifying workflows</li>
        <li>Settled on Avalanche</li>
      </ul>
    </section>
    <section>
      <h2>Get started</h2>
      <p>Launch your first autonomous mission in minutes.</p>
    </section>
  </main>
  <footer>
    <p>Built for the autonomous economy</p>
  </footer>
</body>
</html>
"#;

const RESEARCH_REPORT: &str = r#"# Competitive research report

## Competitor 1: AuroraOps

AuroraOps positions itself as an operations platform for autonomous workflows.
It targets mid-market teams with a scheduling-first product and emphasizes
human approval loops rather than fully autonomous execution. Its pricing is
per-seat with an annual minimum, and its landing page leads with integration
count. Key strengths include a polished onboarding flow and strong enterprise
case studies. Its main weakness is a shallow developer surface for automation
and a closed marketplace.

## Competitor 2: Northwind Agents

Northwind Agents sells a marketplace of task-specific agents for operations
teams. It leads with a catalog of prebuilt agents and a usage-based billing
model. The platform is technically strong and well documented, but the
review cycle for new agents is slow and verification is centralized rather
than proven onchain. Pricing is usage-based with a monthly platform fee.

## Competitor 3: Fleetline

Fleetline focuses on logistics dispatch automation with a narrow vertical
play. It has deep integrations with three major carriers and a strong
reputation in the freight community. However it has no general-purpose
marketplace, no public reputation system for agents, and settlement is
fully custodial. Pricing is contract-based and opaque.

## Positioning recommendation

A decentralized marketplace with onchain escrow, public reputation and
machine-checkable deliverables differentiates clearly on trust, auditability
and open participation. Recommended landing-page angle: provable autonomy
with automatic settlement.
"#;

fn custom_target<'a>(target: &'a str, user: &'a str) -> (&'a str, &'a str) {
    let source = user
        .split_once("```solidity\n")
        .and_then(|(_, body)| body.split_once("\n```"))
        .map(|(source, _)| source)
        .unwrap_or_default();
    (target.strip_prefix("custom:").unwrap_or(target), source)
}

/// Select the deterministic JSON bank entry for the given agent marker.
fn deterministic_bank(agent: &str, kind: &str, target: &str, user: &str) -> String {
    match (agent, kind) {
        ("buyer", "planner") => {
            if target == "audit" {
                serde_json::json!({
                    "tasks": [
                        {"title": "Invariant audit of the benchmark contract", "brief": "Analyze the target contract, write a Foundry invariant test that exposes the known access-control or accounting bug, and prove it fails on the original contract."},
                        {"title": "Minimal remediation patch", "brief": "Produce the smallest possible patch that makes the invariant hold without changing intended behaviour, and re-verify with the same tests."}
                    ]
                })
            } else {
                serde_json::json!({
                    "tasks": [
                        {"title": "Competitive research report", "brief": "Research three competitors, their positioning, pricing and weaknesses, and write a structured markdown report."},
                        {"title": "Landing page build", "brief": "Build a complete, self-contained HTML landing page informed by the research."}
                    ]
                })
            }
            .to_string()
        }
        ("auditor", "audit") => {
            if target == "access-control-vault" {
                serde_json::json!({
                    "title": "Missing access control on treasury management",
                    "severity": "high",
                    "description": "setTreasury and sweep have no caller check, so any account can redirect the treasury and drain the vault balance.",
                    "invariant": "Only the owner can change the treasury or move funds",
                    "testSource": VAULT_INVARIANT_TEST,
                    "functionalTest": VAULT_FUNCTIONAL_TEST
                })
                .to_string()
            } else if target == "accounting-pool" {
                serde_json::json!({
                    "title": "Withdrawal bonus is paid but never debited",
                    "severity": "critical",
                    "description": "withdraw pays amount plus a 25% bonus but debits only amount, so repeated withdrawals drain the pool below the sum of recorded balances.",
                    "invariant": "The pool balance always covers recorded balances; no depositor withdraws more than entitled",
                    "testSource": POOL_INVARIANT_TEST,
                    "functionalTest": POOL_FUNCTIONAL_TEST
                })
                .to_string()
            } else if target == "treasury-vault" {
                serde_json::json!({
                    "title": "Missing owner check on withdraw",
                    "severity": "high",
                    "description": "withdraw(to, amount) has no caller check, so any account can drain the full vault balance to any recipient.",
                    "invariant": "Only the owner can move funds out of the vault",
                    "testSource": TREASURY_INVARIANT_TEST,
                    "functionalTest": TREASURY_FUNCTIONAL_TEST
                })
                .to_string()
            } else {
                let (name, source) = custom_target(target, user);
                let report = crate::agents::deterministic_audit(name, source);
                let mut output = report.findings.first().map(|f| serde_json::json!(f))
                    .unwrap_or_else(|| serde_json::json!({
                        "title": "Custom contract review",
                        "severity": "info",
                        "description": report.summary,
                        "invariant": "No specific violation identified"
                    }));
                output["testSource"] = serde_json::json!(report.invariant_test);
                output.to_string()
            }
        }
        ("patcher", "remediate") => {
            if target == "access-control-vault" {
                serde_json::json!({
                    "diff": "--- AccessControlVault.sol\n+++ AccessControlVault.sol\n@@ setTreasury\n+        if (msg.sender != owner) revert NotOwner();\n@@ sweep\n+        if (msg.sender != owner) revert NotOwner();\n",
                    "patchedSource": VAULT_PATCH
                })
                .to_string()
            } else if target == "accounting-pool" {
                serde_json::json!({
                    "diff": "--- AccountingPool.sol\n+++ AccountingPool.sol\n@@ withdraw\n-        balances[msg.sender] -= amount;\n-        totalAccounted -= amount;\n+        balances[msg.sender] -= amount + bonus;\n+        totalAccounted -= amount + bonus;\n",
                    "patchedSource": POOL_PATCH
                })
                .to_string()
            } else if target == "treasury-vault" {
                serde_json::json!({
                    "diff": "--- TreasuryVault.sol\n+++ TreasuryVault.sol\n@@ withdraw\n+        if (msg.sender != owner) revert NotOwner();\n",
                    "patchedSource": TREASURY_PATCH
                })
                .to_string()
            } else {
                let (name, source) = custom_target(target, user);
                let report = crate::agents::deterministic_audit(name, source);
                let patch = crate::agents::deterministic_patch(name, source, &report.findings);
                serde_json::json!({
                    "diff": "",
                    "patchedSource": patch
                })
                .to_string()
            }
        }
        ("researcher", "research") => {
            serde_json::json!({
                "report": RESEARCH_REPORT,
                "findings": [
                    {"name": "AuroraOps", "url": "https://example.com/auroraops", "summary": "Operations platform with human approval loops; per-seat pricing."},
                    {"name": "Northwind Agents", "url": "https://example.com/northwind", "summary": "Agent marketplace with centralized verification and usage billing."},
                    {"name": "Fleetline", "url": "https://example.com/fleetline", "summary": "Logistics-focused automation with custodial settlement."}
                ]
            })
            .to_string()
        }
        ("developer", "develop") => {
            serde_json::json!({
                "artifact": LANDING_PAGE,
                "summary": "Self-contained landing page built from the competitive research.",
                "files": [{"path": "index.html", "content": LANDING_PAGE}]
            })
            .to_string()
        }
        ("bidder", _) => {
            let n = user.as_bytes().first().copied().unwrap_or(0) as usize % 3;
            let summaries = [
                "Complete the task with deterministic verification and full evidence trail.",
                "Fast turnaround with machine-checkable deliverables.",
                "Proven track record on similar marketplace tasks.",
            ];
            serde_json::json!({
                "summary": summaries[n],
                "priceAvax": null
            })
            .to_string()
        }
        _ => serde_json::json!({"summary": "deterministic fallback", "note": "no template for this marker"}).to_string(),
    }
}

/// Strip markdown code fences and locate the first JSON object.
pub fn extract_json_object(raw: &str) -> Result<String, LlmError> {
    let raw = raw.trim();
    let raw = raw
        .strip_prefix("```json")
        .or_else(|| raw.strip_prefix("```"))
        .map(|s| s.strip_suffix("```").unwrap_or(s).trim())
        .unwrap_or(raw);
    let start = raw
        .find('{')
        .ok_or_else(|| LlmError::Parse("no JSON object in response".into()))?;
    let end = raw
        .rfind('}')
        .ok_or_else(|| LlmError::Parse("no JSON object in response".into()))?;
    if end <= start {
        return Err(LlmError::Parse("malformed JSON object in response".into()));
    }
    Ok(raw[start..=end].to_string())
}

// ---------------------------------------------------------------------------
// Typed events for WebSocket streaming
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MercuryEventType {
    #[serde(rename = "mission.created")]
    MissionCreated,
    #[serde(rename = "mission.planned")]
    MissionPlanned,
    #[serde(rename = "agent.discovered")]
    AgentDiscovered,
    #[serde(rename = "task.created")]
    TaskCreated,
    #[serde(rename = "proposal.submitted")]
    ProposalSubmitted,
    #[serde(rename = "proposal.accepted")]
    ProposalAccepted,
    #[serde(rename = "task.started")]
    TaskStarted,
    #[serde(rename = "agent.log")]
    AgentLog,
    #[serde(rename = "deliverable.submitted")]
    DeliverableSubmitted,
    #[serde(rename = "verification.output")]
    VerificationOutput,
    #[serde(rename = "verification.completed")]
    VerificationCompleted,
    #[serde(rename = "finding.reported")]
    FindingReported,
    #[serde(rename = "remediation.proposed")]
    RemediationProposed,
    #[serde(rename = "task.retry")]
    TaskRetry,
    #[serde(rename = "task.settled")]
    TaskSettled,
    #[serde(rename = "reputation.updated")]
    ReputationUpdated,
    #[serde(rename = "budget.refunded")]
    BudgetRefunded,
    #[serde(rename = "mission.completed")]
    MissionCompleted,
    #[serde(rename = "mission.error")]
    MissionError,
}

impl fmt::Display for MercuryEventType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            MercuryEventType::MissionCreated => "mission.created",
            MercuryEventType::MissionPlanned => "mission.planned",
            MercuryEventType::AgentDiscovered => "agent.discovered",
            MercuryEventType::TaskCreated => "task.created",
            MercuryEventType::ProposalSubmitted => "proposal.submitted",
            MercuryEventType::ProposalAccepted => "proposal.accepted",
            MercuryEventType::TaskStarted => "task.started",
            MercuryEventType::AgentLog => "agent.log",
            MercuryEventType::DeliverableSubmitted => "deliverable.submitted",
            MercuryEventType::VerificationOutput => "verification.output",
            MercuryEventType::VerificationCompleted => "verification.completed",
            MercuryEventType::FindingReported => "finding.reported",
            MercuryEventType::RemediationProposed => "remediation.proposed",
            MercuryEventType::TaskRetry => "task.retry",
            MercuryEventType::TaskSettled => "task.settled",
            MercuryEventType::ReputationUpdated => "reputation.updated",
            MercuryEventType::BudgetRefunded => "budget.refunded",
            MercuryEventType::MissionCompleted => "mission.completed",
            MercuryEventType::MissionError => "mission.error",
        };
        write!(f, "{s}")
    }
}

/// One streamed mission event; the JSON shape matches the API contract.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MissionEvent {
    pub seq: u64,
    pub mission_id: String,
    #[serde(rename = "type")]
    pub event_type: MercuryEventType,
    pub timestamp: String,
    pub actor: String,
    pub message: String,
    pub task_id: Option<u64>,
    pub chain: Option<ChainRef>,
    pub data: serde_json::Value,
}

impl MissionEvent {
    /// The WebSocket envelope for this event: `{"event":"mercury","data":{...}}`.
    pub fn ws_frame(&self) -> String {
        serde_json::json!({"event": "mercury", "data": self}).to_string()
    }
}

/// WebSocket snapshot envelope: mission + full event history.
pub fn snapshot_frame(mission: &Mission, events: &[MissionEvent]) -> String {
    serde_json::json!({"event": "snapshot", "data": {"mission": mission, "events": events}})
        .to_string()
}

/// Sink for streamed events; the WebSocket layer forwards what it receives.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: MissionEvent);
}

/// Collects events in memory (tests, deterministic replay).
#[derive(Default)]
pub struct VecSink {
    events: Mutex<Vec<MissionEvent>>,
}

impl VecSink {
    pub fn events(&self) -> Vec<MissionEvent> {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl EventSink for VecSink {
    fn emit(&self, event: MissionEvent) {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event);
    }
}

/// Broadcasts every event to WebSocket subscribers and keeps the history for
/// late readers (the `/events?after=<seq>` replay endpoint).
pub struct BroadcastSink {
    tx: broadcast::Sender<MissionEvent>,
    history: Mutex<Vec<MissionEvent>>,
}

impl BroadcastSink {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self {
            tx,
            history: Mutex::new(Vec::new()),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<MissionEvent> {
        self.tx.subscribe()
    }

    pub fn history(&self) -> Vec<MissionEvent> {
        self.history
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn history_after(&self, seq: u64) -> Vec<MissionEvent> {
        self.history
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|e| e.seq > seq)
            .cloned()
            .collect()
    }
}

impl EventSink for BroadcastSink {
    fn emit(&self, event: MissionEvent) {
        self.history
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.clone());
        let _ = self.tx.send(event);
    }
}

// ---------------------------------------------------------------------------
// Typed mission/task/deliverable records (mirrors the shared API types)
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MissionMode {
    Audit,
    Mission,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    Research,
    Audit,
    Develop,
    Remediate,
    Verify,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
    Info,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CreateMissionRequest {
    pub mode: MissionMode,
    #[serde(default)]
    pub title: Option<String>,
    pub prompt: String,
    pub budget_avax: String,
    #[serde(default)]
    pub target_id: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub max_retries: Option<u8>,
    #[serde(default)]
    pub deadline_minutes: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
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

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Deliverable {
    pub task_id: u64,
    /// "report" | "source" | "patch" | "test" | "artifact"
    pub kind: String,
    pub title: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub deliverable_hash: String,
    pub evidence_hash: String,
    pub attempt: u8,
}

#[derive(Serialize, Clone, Debug)]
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

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TaskInfo {
    pub task_id: u64,
    pub mission_id: u64,
    pub title: String,
    pub kind: TaskKind,
    pub status: TaskStatus,
    pub verifier: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub specialist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price_avax: Option<String>,
    pub max_budget_avax: String,
    pub max_retries: u8,
    pub retry_count: u8,
    pub proposals: Vec<ProposalInfo>,
    pub deliverables: Vec<Deliverable>,
    pub verifications: Vec<VerificationReport>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub step: MercuryEventType,
    pub tx_hash: String,
    pub snowtrace_url: String,
    pub block_number: Option<u64>,
    pub from: String,
    pub to: Option<String>,
    pub value_avax: String,
    pub timestamp: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MissionResult {
    pub summary: String,
    pub spent_avax: String,
    pub refunded_avax: String,
}

/// Full backend-side mission record, serialized exactly like the API
/// contract's `Mission` shape.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Mission {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub onchain_mission_id: Option<u64>,
    pub mode: MissionMode,
    pub title: String,
    pub prompt: String,
    pub budget_avax: String,
    pub phase: MissionPhase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    pub tasks: Vec<TaskInfo>,
    pub findings: Vec<Finding>,
    pub ledger: Vec<LedgerEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<MissionResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

// ---------------------------------------------------------------------------
// Presets (benchmark contracts for Mode A)
// ---------------------------------------------------------------------------

/// Benchmark preset: the three intentionally-buggy demo contracts.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PresetTarget {
    pub id: String,
    pub name: String,
    pub contract_name: String,
    pub known_issue: String,
    pub invariant: String,
    pub source: String,
}

/// `AccessControlVault` — `setTreasury`/`sweep` have no owner check.
pub const ACCESS_CONTROL_VAULT_SOURCE: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccessControlVault
/// @notice Demo vault with an owner-managed treasury.
/// Invariant under test: only the owner may change the treasury or sweep funds.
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

    function setTreasury(address newTreasury) external {
        treasury = newTreasury;
    }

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
"#;

/// `AccountingPool` — the withdrawal bonus is paid but never debited.
pub const ACCOUNTING_POOL_SOURCE: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title AccountingPool
/// @notice Demo pooled deposit contract that pays a fixed bonus on withdrawal.
/// Invariant under test: the pool balance always covers recorded balances.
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
"#;

/// `TreasuryVault` — `withdraw` has no owner check.
pub const TREASURY_VAULT_SOURCE: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

interface IAuditTarget {
    function pause() external;
    function paused() external view returns (bool);
}

/// @title TreasuryVault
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
"#;

/// The three Mode A presets served to API consumers.
pub fn audit_presets() -> Vec<PresetTarget> {
    vec![
        PresetTarget {
            id: "access-control-vault".to_string(),
            name: "AccessControlVault".to_string(),
            contract_name: "AccessControlVault".to_string(),
            known_issue: "setTreasury and sweep have no owner check".to_string(),
            invariant: "only the owner can change the treasury or move funds".to_string(),
            source: ACCESS_CONTROL_VAULT_SOURCE.to_string(),
        },
        PresetTarget {
            id: "accounting-pool".to_string(),
            name: "AccountingPool".to_string(),
            contract_name: "AccountingPool".to_string(),
            known_issue: "withdraw pays amount + 25% bonus but debits only amount".to_string(),
            invariant: "pool balance always covers recorded balances".to_string(),
            source: ACCOUNTING_POOL_SOURCE.to_string(),
        },
        PresetTarget {
            id: "treasury-vault".to_string(),
            name: "TreasuryVault".to_string(),
            contract_name: "TreasuryVault".to_string(),
            known_issue: "withdraw has no owner check".to_string(),
            invariant: "only the owner can move funds out of the vault".to_string(),
            source: TREASURY_VAULT_SOURCE.to_string(),
        },
    ]
}

// ---------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------

pub struct MercuryConfig {
    pub rpc_url: String,
    pub chain_id: u64,
    pub registry_address: String,
    pub escrow_address: String,
    pub buyer_key: Option<String>,
    pub researcher_key: Option<String>,
    pub developer_key: Option<String>,
    pub verifier_key: Option<String>,
    pub verifier_address: String,
    pub buyer_address: String,
    pub llm_provider: String,
    pub openai_key: Option<String>,
    pub openai_base: String,
    pub openai_model: String,
    pub deepseek_key: Option<String>,
    pub deepseek_base: String,
    pub deepseek_model: String,
    pub json_mode: bool,
    pub max_candidates: usize,
    pub deadline_minutes: u64,
    pub default_max_retries: u8,
    pub simulate_only: bool,
}

/// `CHAIN_ID` from the environment, falling back to the Fuji C-Chain testnet
/// default (43113) when unset, empty, or unparsable.
fn chain_id_or_fuji(value: Option<String>) -> u64 {
    value
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(crate::config::FUJI_CHAIN_ID)
}

impl MercuryConfig {
    pub fn from_env() -> Self {
        fn env(key: &str) -> Option<String> {
            std::env::var(key).ok().filter(|v| !v.is_empty())
        }
        let chain_id: u64 = chain_id_or_fuji(env("CHAIN_ID"));
        // Demo wallet addresses as last-resort defaults for local runs.
        const DEMO_BUYER: &str = "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8";
        const DEMO_VERIFIER: &str = "0x375D6b9161C1Cd82129d2AE989a162E4B7084809";
        let buyer_key = env("BUYER_PRIVATE_KEY");
        let verifier_key = env("VERIFIER_PRIVATE_KEY");
        let buyer_address = buyer_key
            .as_deref()
            .and_then(|k| Signer::from_private_key(k).ok())
            .map(|s| s.address)
            .or_else(|| env("BUYER_ADDRESS"))
            .unwrap_or_else(|| DEMO_BUYER.to_string());
        let verifier_address = verifier_key
            .as_deref()
            .and_then(|k| Signer::from_private_key(k).ok())
            .map(|s| s.address)
            .or_else(|| env("VERIFIER_ADDRESS"))
            .unwrap_or_else(|| DEMO_VERIFIER.to_string());
        let registry = env("MERCURY_REGISTRY_ADDRESS").unwrap_or_default();
        let escrow = env("MERCURY_ESCROW_ADDRESS").unwrap_or_default();
        let simulate_only = registry.is_empty() || escrow.is_empty() || buyer_key.is_none();
        Self {
            rpc_url: env("FUJI_RPC_URL").unwrap_or_else(|| crate::config::FUJI_RPC_URL.to_string()),
            chain_id,
            registry_address: registry,
            escrow_address: escrow,
            buyer_key,
            researcher_key: env("RESEARCHER_PRIVATE_KEY"),
            developer_key: env("DEVELOPER_PRIVATE_KEY"),
            verifier_key,
            verifier_address,
            buyer_address,
            llm_provider: env("MERCURY_LLM_PROVIDER").unwrap_or_else(|| "auto".to_string()),
            openai_key: env("OPENAI_API_KEY"),
            openai_base: env("OPENAI_BASE_URL")
                .unwrap_or_else(|| "https://api.openai.com/v1".to_string()),
            openai_model: env("OPENAI_MODEL").unwrap_or_else(|| "gpt-4o-mini".to_string()),
            deepseek_key: env("DEEPSEEK_API_KEY"),
            deepseek_base: env("DEEPSEEK_BASE_URL")
                .unwrap_or_else(|| "https://api.deepseek.com".to_string()),
            deepseek_model: env("DEEPSEEK_MODEL").unwrap_or_else(|| "deepseek-chat".to_string()),
            json_mode: env("MERCURY_LLM_JSON_MODE")
                .map(|v| v != "0")
                .unwrap_or(true),
            max_candidates: env("MERCURY_MAX_CANDIDATES")
                .and_then(|v| v.parse().ok())
                .unwrap_or(4),
            deadline_minutes: env("MERCURY_DEADLINE_MINUTES")
                .and_then(|v| v.parse().ok())
                .unwrap_or(60),
            default_max_retries: env("MERCURY_MAX_RETRIES")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
            simulate_only,
        }
    }
}

// ---------------------------------------------------------------------------
// Planning
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct PlannedTask {
    pub kind: TaskKind,
    pub title: String,
    pub brief: String,
    pub max_budget_wei: u128,
    pub max_retries: u8,
}

/// Decompose the mission deterministically; the buyer LLM (when configured)
/// may refine titles and briefs, and the deterministic plan always applies
/// on parse failure.
pub fn plan_mission(
    req: &CreateMissionRequest,
    budget_wei: u128,
    max_retries: u8,
) -> Vec<PlannedTask> {
    match req.mode {
        MissionMode::Audit => vec![
            PlannedTask {
                kind: TaskKind::Audit,
                title: "Invariant audit of the benchmark contract".to_string(),
                brief: "Analyze the target contract, write a test that exposes the known bug, and prove it fails on the original contract.".to_string(),
                max_budget_wei: budget_wei * 6 / 10,
                max_retries,
            },
            PlannedTask {
                kind: TaskKind::Remediate,
                title: "Minimal remediation patch".to_string(),
                brief: "Produce the smallest patch that makes the invariant hold without changing intended behaviour.".to_string(),
                max_budget_wei: budget_wei * 4 / 10,
                max_retries,
            },
        ],
        MissionMode::Mission => vec![
            PlannedTask {
                kind: TaskKind::Research,
                title: "Competitive research report".to_string(),
                brief: "Research three competitors and write a structured markdown report.".to_string(),
                max_budget_wei: budget_wei * 3 / 10,
                max_retries,
            },
            PlannedTask {
                kind: TaskKind::Develop,
                title: "Landing page build".to_string(),
                brief: "Build a complete, self-contained HTML landing page informed by the research.".to_string(),
                max_budget_wei: budget_wei * 7 / 10,
                max_retries,
            },
        ],
    }
}

fn kind_tag(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Research => "research",
        TaskKind::Audit => "audit",
        TaskKind::Develop => "develop",
        TaskKind::Remediate => "remediate",
        TaskKind::Verify => "verify",
    }
}

fn role_for_kind(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Audit | TaskKind::Research => "researcher",
        TaskKind::Develop | TaskKind::Remediate => "developer",
        TaskKind::Verify => "verifier",
    }
}

/// Specialist marker used in prompts and the deterministic bank.
fn agent_tag_for_kind(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Audit => "auditor",
        TaskKind::Remediate => "patcher",
        TaskKind::Research => "researcher",
        TaskKind::Develop => "developer",
        TaskKind::Verify => "verifier",
    }
}

// ---------------------------------------------------------------------------
// Clock
// ---------------------------------------------------------------------------

fn sys_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// RFC3339 UTC timestamp from unix seconds (no external date dependency).
pub fn iso_timestamp(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    let (h, rem) = (rem / 3600, rem % 3600);
    let (mi, s) = (rem / 60, rem % 60);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}.000Z")
}

// ---------------------------------------------------------------------------
// Specialist execution parsing
// ---------------------------------------------------------------------------

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct AuditorOutput {
    title: String,
    severity: String,
    description: String,
    invariant: String,
    test_source: String,
    #[serde(default)]
    functional_test: Option<String>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct PatcherOutput {
    #[serde(default)]
    diff: String,
    patched_source: String,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct ResearcherOutput {
    report: String,
    #[serde(default)]
    findings: Vec<serde_json::Value>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct DeveloperOutput {
    artifact: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    files: Vec<serde_json::Value>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct BidOutput {
    #[serde(default)]
    summary: String,
    #[serde(default)]
    price_avax: Option<String>,
}

fn severity_of(s: &str) -> Severity {
    match s.to_ascii_lowercase().as_str() {
        "critical" => Severity::Critical,
        "high" => Severity::High,
        "medium" => Severity::Medium,
        "low" => Severity::Low,
        _ => Severity::Info,
    }
}

/// Everything the verifier needs to settle one task attempt.
enum TaskEvidence {
    /// Mode A: prove the finding on the original contract.
    AuditProve {
        original: String,
        contract_name: String,
        test: String,
        functional_test: Option<String>,
    },
    /// Mode A: prove the remediation (invariant fails before, all pass after).
    Remediate {
        original: String,
        contract_name: String,
        test: String,
        functional_test: Option<String>,
        patched: String,
    },
    /// Mode B: deterministic structural checks.
    Mission { v: verifier::MissionVerification },
}

struct Execution {
    deliverable: Deliverable,
    evidence: TaskEvidence,
    /// Audit tasks carry their functional test forward for the remediation.
    functional_test: Option<String>,
    /// Audit tasks produce a typed finding recorded on the mission.
    finding: Option<Finding>,
}

// ---------------------------------------------------------------------------
// The orchestrator
// ---------------------------------------------------------------------------

pub struct Orchestrator {
    cfg: MercuryConfig,
    chain: Arc<dyn ChainClient>,
    llm: Arc<dyn Llm>,
    sink: Arc<dyn EventSink>,
    clock: fn() -> u64,
    seq: AtomicU64,
    mission_counter: AtomicU64,
}

impl Orchestrator {
    /// Build from environment: real Fuji client when contract addresses and
    /// keys are configured, otherwise the deterministic simulated chain.
    pub fn from_env(sink: Arc<dyn EventSink>) -> Self {
        let cfg = MercuryConfig::from_env();
        Self::configured(cfg, sink)
    }

    pub(crate) fn configured(cfg: MercuryConfig, sink: Arc<dyn EventSink>) -> Self {
        let llm = Self::build_llm(&cfg);
        let chain = Self::build_chain(&cfg);
        Self::with_parts(cfg, chain, llm, sink, sys_clock)
    }

    pub fn with_parts(
        cfg: MercuryConfig,
        chain: Arc<dyn ChainClient>,
        llm: Arc<dyn Llm>,
        sink: Arc<dyn EventSink>,
        clock: fn() -> u64,
    ) -> Self {
        Self {
            cfg,
            chain,
            llm,
            sink,
            clock,
            seq: AtomicU64::new(0),
            mission_counter: AtomicU64::new(0),
        }
    }

    fn build_llm(cfg: &MercuryConfig) -> Arc<dyn Llm> {
        let provider = cfg.llm_provider.as_str();
        let primary = match provider {
            "openai" => cfg.openai_key.as_ref().map(|key| {
                ChatCompletionsLlm::new(&cfg.openai_base, key, &cfg.openai_model, cfg.json_mode)
            }),
            "deepseek" => cfg.deepseek_key.as_ref().map(|key| {
                ChatCompletionsLlm::new(&cfg.deepseek_base, key, &cfg.deepseek_model, cfg.json_mode)
            }),
            "deterministic" => None,
            _ => cfg
                .deepseek_key
                .as_ref()
                .map(|key| {
                    ChatCompletionsLlm::new(
                        &cfg.deepseek_base,
                        key,
                        &cfg.deepseek_model,
                        cfg.json_mode,
                    )
                })
                .or_else(|| {
                    cfg.openai_key.as_ref().map(|key| {
                        ChatCompletionsLlm::new(
                            &cfg.openai_base,
                            key,
                            &cfg.openai_model,
                            cfg.json_mode,
                        )
                    })
                }),
        };
        Arc::new(LlmRouter::new(primary))
    }

    fn build_chain(cfg: &MercuryConfig) -> Arc<dyn ChainClient> {
        if cfg.simulate_only {
            return Arc::new(SimulatedChain::seeded(
                &cfg.buyer_address,
                &cfg.verifier_address,
            ));
        }
        let mut keys = BTreeMap::new();
        for (role, key) in [
            ("buyer", &cfg.buyer_key),
            ("researcher", &cfg.researcher_key),
            ("developer", &cfg.developer_key),
            ("verifier", &cfg.verifier_key),
        ] {
            if let Some(k) = key
                && let Ok(signer) = Signer::from_private_key(k)
            {
                keys.insert(role.to_string(), signer);
            }
        }
        if keys.is_empty() {
            return Arc::new(SimulatedChain::seeded(
                &cfg.buyer_address,
                &cfg.verifier_address,
            ));
        }
        Arc::new(FujiChain::new(
            &cfg.rpc_url,
            cfg.chain_id,
            &cfg.registry_address,
            &cfg.escrow_address,
            &keys,
            &cfg.buyer_address,
        ))
    }

    fn next_seq(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }

    fn emit(&self, event: MissionEvent) {
        self.sink.emit(event);
    }

    fn event(
        &self,
        mission_id: &str,
        event_type: MercuryEventType,
        actor: &str,
        message: impl Into<String>,
    ) -> MissionEvent {
        MissionEvent {
            seq: self.next_seq(),
            mission_id: mission_id.to_string(),
            event_type,
            timestamp: iso_timestamp(self.now()),
            actor: actor.to_string(),
            message: message.into(),
            task_id: None,
            chain: None,
            data: serde_json::Value::Object(Default::default()),
        }
    }

    fn ledger(&self, mission: &mut Mission, step: MercuryEventType, receipt: &TxReceipt) {
        mission.ledger.push(LedgerEntry {
            step,
            tx_hash: receipt.chain.tx_hash.clone(),
            snowtrace_url: receipt.chain.snowtrace_url.clone(),
            block_number: receipt.chain.block_number,
            from: receipt.from.clone(),
            to: receipt.to.clone(),
            value_avax: wei_to_avax(receipt.value_wei),
            timestamp: iso_timestamp(self.now()),
        });
    }

    fn agent_prompt(
        &self,
        agent_tag: &str,
        kind: TaskKind,
        target: &str,
        brief: &str,
        extra_context: &str,
    ) -> (String, String) {
        let system = format!(
            "You are the {agent_tag} specialist of MERCURY, an autonomous AI agent marketplace on Avalanche. \
Work independently, be precise, and return a single JSON object with no surrounding text.\n\
AGENT: {agent_tag}\nKIND: {}\nTARGET: {target}",
            kind_tag(kind)
        );
        let user = format!("Task brief: {brief}\n{extra_context}");
        (system, user)
    }

    /// Run one full mission lifecycle. Emits typed events for streaming and
    /// returns the completed mission record.
    pub async fn run(&self, req: CreateMissionRequest) -> Result<Mission, OrchestratorError> {
        let mission_id = format!(
            "m_{:02}",
            self.mission_counter.fetch_add(1, Ordering::Relaxed) + 1
        );
        self.run_with_id(mission_id, req).await
    }

    pub(crate) async fn run_with_id(
        &self,
        mission_id: String,
        req: CreateMissionRequest,
    ) -> Result<Mission, OrchestratorError> {
        let result = self.execute_mission(mission_id.clone(), req).await;
        if let Err(error) = &result {
            self.emit(self.event(
                &mission_id,
                MercuryEventType::MissionError,
                "system",
                error.to_string(),
            ));
        }
        result
    }

    async fn execute_mission(
        &self,
        mission_id: String,
        req: CreateMissionRequest,
    ) -> Result<Mission, OrchestratorError> {
        let budget_wei = avax_to_wei(&req.budget_avax)?;
        if budget_wei == 0 {
            return Err(OrchestratorError::InvalidRequest(
                "budget must be > 0".into(),
            ));
        }
        if req.prompt.trim().is_empty() {
            return Err(OrchestratorError::InvalidRequest(
                "prompt must not be empty".into(),
            ));
        }
        // The escrow contract reopens a task only while retryCount < maxRetries,
        // so a task always gets at least one attempt; clamp accordingly.
        let max_retries = req
            .max_retries
            .unwrap_or(self.cfg.default_max_retries)
            .max(1);
        let deadline_minutes = req.deadline_minutes.unwrap_or(self.cfg.deadline_minutes);
        let title = req.title.clone().unwrap_or_else(|| match req.mode {
            MissionMode::Audit => {
                "Smart-Contract Invariant Verification & Auto-Remediation".to_string()
            }
            MissionMode::Mission => "General Autonomous Mission".to_string(),
        });
        let created_at = iso_timestamp(self.now());

        let mut mission = Mission {
            id: mission_id.clone(),
            onchain_mission_id: None,
            mode: req.mode,
            title: title.clone(),
            prompt: req.prompt.clone(),
            budget_avax: req.budget_avax.clone(),
            phase: MissionPhase::Planning,
            target_id: req.target_id.clone(),
            tasks: Vec::new(),
            findings: Vec::new(),
            ledger: Vec::new(),
            result: None,
            error: None,
            created_at: created_at.clone(),
            updated_at: created_at,
        };

        // Resolve the Mode A target source up front.
        let (contract_name, original_source) = match req.mode {
            MissionMode::Audit => {
                if let Some(source) = &req.source {
                    if source.trim().is_empty() {
                        return Err(OrchestratorError::InvalidRequest(
                            "source must not be empty".into(),
                        ));
                    }
                    (infer_contract_name(source), source.clone())
                } else if let Some(target_id) = &req.target_id {
                    let preset = audit_presets()
                        .into_iter()
                        .find(|p| &p.id == target_id)
                        .ok_or_else(|| {
                            OrchestratorError::InvalidRequest(format!(
                                "unknown preset target: {target_id}"
                            ))
                        })?;
                    (preset.contract_name, preset.source)
                } else {
                    return Err(OrchestratorError::InvalidRequest(
                        "audit mode requires targetId or source".into(),
                    ));
                }
            }
            MissionMode::Mission => (String::new(), String::new()),
        };

        // Plan the mission; the buyer agent may refine titles and briefs, and
        // the deterministic plan always applies when the refinement is unusable.
        let mut plan = plan_mission(&req, budget_wei, max_retries);
        let planner_system = format!(
            "You are the buyer agent of MERCURY, an autonomous AI agent marketplace on Avalanche. \
Return a single JSON object.\nAGENT: buyer\nKIND: planner\nTARGET: {}",
            match req.mode {
                MissionMode::Audit => "audit",
                MissionMode::Mission => "mission",
            }
        );
        let planner_user = format!(
            "Mission prompt: {}\nBudget: {} AVAX",
            req.prompt, req.budget_avax
        );
        if let Ok(raw) = self.llm.complete_json(&planner_system, &planner_user).await
            && let Ok(json) = extract_json_object(&raw)
            && let Ok(map) = serde_json::from_str::<serde_json::Value>(&json)
            && let Some(tasks) = map.get("tasks").and_then(|t| t.as_array())
        {
            for (i, t) in tasks.iter().take(plan.len()).enumerate() {
                if let Some(title) = t.get("title").and_then(|v| v.as_str())
                    && !title.trim().is_empty()
                {
                    plan[i].title = title.to_string();
                }
                if let Some(brief) = t.get("brief").and_then(|v| v.as_str())
                    && !brief.trim().is_empty()
                {
                    plan[i].brief = brief.to_string();
                }
            }
        }

        // Open the mission onchain (escrow the budget), then emit events.
        let deadline = self.now() + deadline_minutes * 60;
        let mission_hash = content_hash(&req.prompt);
        let (onchain_id, receipt) = self
            .chain
            .create_mission(&title, &mission_hash, deadline, budget_wei)
            .await?;
        mission.onchain_mission_id = Some(onchain_id);
        mission.phase = MissionPhase::Created;
        self.ledger(&mut mission, MercuryEventType::MissionCreated, &receipt);

        let mut ev = self.event(
            &mission_id,
            MercuryEventType::MissionCreated,
            "buyer",
            format!(
                "Mission opened onchain with {} AVAX escrowed",
                req.budget_avax
            ),
        );
        ev.chain = Some(receipt.chain);
        ev.data = serde_json::json!({
            "mode": match req.mode { MissionMode::Audit => "audit", MissionMode::Mission => "mission" },
            "title": title,
            "budgetAvax": req.budget_avax,
            "onchainMissionId": onchain_id
        });
        self.emit(ev);

        let mut planned = self.event(
            &mission_id,
            MercuryEventType::MissionPlanned,
            "buyer",
            format!("Mission decomposed into {} task(s)", plan.len()),
        );
        planned.data = serde_json::json!({
            "tasks": plan.iter().map(|t| serde_json::json!({
                "title": t.title,
                "kind": kind_tag(t.kind),
                "maxBudgetAvax": wei_to_avax(t.max_budget_wei),
                "maxRetries": t.max_retries
            })).collect::<Vec<_>>()
        });
        self.emit(planned);

        // Execute the tasks sequentially (deterministic ordering).
        let mut audit_test: Option<String> = None;
        let mut audit_functional: Option<String> = None;
        let mut research_report: Option<String> = None;
        for (i, task_plan) in plan.iter().enumerate() {
            let phase = match task_plan.kind {
                TaskKind::Audit | TaskKind::Research => MissionPhase::Bidding,
                TaskKind::Remediate | TaskKind::Develop => MissionPhase::Executing,
                TaskKind::Verify => MissionPhase::Verifying,
            };
            mission.phase = phase;
            let task = self
                .run_task(
                    &mut mission,
                    task_plan,
                    i,
                    &contract_name,
                    &original_source,
                    audit_test.as_deref(),
                    audit_functional.as_deref(),
                    research_report.as_deref(),
                )
                .await;
            let (task_id, finished, functional_test) = task?;
            if let Some(ft) = functional_test {
                audit_functional = Some(ft);
            }
            // Carry Mode A artefacts between the audit and remediation tasks.
            if let Some(t) = mission.tasks.iter().find(|t| t.task_id == task_id) {
                if t.kind == TaskKind::Audit {
                    for d in &t.deliverables {
                        if d.kind == "test" {
                            audit_test = Some(d.content.clone());
                        }
                    }
                }
                if t.kind == TaskKind::Research {
                    for d in &t.deliverables {
                        if d.kind == "report" {
                            research_report = Some(d.content.clone());
                        }
                    }
                }
                if t.kind == TaskKind::Remediate && finished {
                    for finding in mission.findings.iter_mut() {
                        finding.remediated = true;
                    }
                }
            }
            if !finished {
                // The task failed after exhausting retries; the escrow already
                // returned its price to the budget. Keep going with the rest.
                let mut log = self.event(
                    &mission_id,
                    MercuryEventType::AgentLog,
                    "system",
                    format!("task {task_id} failed after retries; continuing the mission"),
                );
                log.task_id = Some(task_id);
                log.data =
                    serde_json::json!({"level": "warn", "text": "task failed after retries"});
                self.emit(log);
            }
        }

        // Settle the mission: refund the unused budget and finish.
        mission.phase = MissionPhase::Settling;
        let spent_wei: u128 = mission
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .filter_map(|t| t.price_avax.as_deref())
            .map(|p| avax_to_wei(p).unwrap_or(0))
            .sum();
        let refunded_wei = budget_wei.saturating_sub(spent_wei);
        let mut refund_chain: Option<ChainRef> = None;
        let mut refund_note: Option<String> = None;
        match self.chain.refund_unused_budget(onchain_id).await {
            Ok(receipt) => {
                self.ledger(&mut mission, MercuryEventType::BudgetRefunded, &receipt);
                refund_chain = Some(receipt.chain);
            }
            Err(ChainError::Revert(r)) if r == "NothingToRefund" => {
                refund_note = Some("nothing to refund".to_string());
            }
            Err(e) => {
                refund_note = Some(format!("refund skipped: {e}"));
                let mut log = self.event(
                    &mission_id,
                    MercuryEventType::AgentLog,
                    "system",
                    format!("refund skipped: {e}"),
                );
                log.data =
                    serde_json::json!({"level": "warn", "text": format!("refund skipped: {e}")});
                self.emit(log);
            }
        }
        // The event is built after the transaction so seq ordering matches
        // emission order in the stream.
        let mut refunded_ev = self.event(
            &mission_id,
            MercuryEventType::BudgetRefunded,
            "buyer",
            format!("{} AVAX returned to the buyer", wei_to_avax(refunded_wei)),
        );
        if let Some(chain) = refund_chain {
            refunded_ev.chain = Some(chain);
        }
        let mut refund_data = serde_json::json!({
            "onchainMissionId": onchain_id,
            "amountAvax": wei_to_avax(refunded_wei)
        });
        if let Some(note) = refund_note {
            refund_data["note"] = serde_json::json!(note);
        }
        refunded_ev.data = refund_data;
        self.emit(refunded_ev);

        let all_passed = mission
            .tasks
            .iter()
            .all(|t| t.status == TaskStatus::Completed);
        let summary = if all_passed {
            format!(
                "Mission completed: {} task(s) settled, {} AVAX paid, {} AVAX refunded",
                mission.tasks.len(),
                wei_to_avax(spent_wei),
                wei_to_avax(refunded_wei)
            )
        } else {
            format!(
                "Mission completed with failed task(s): {} AVAX paid, {} AVAX refunded",
                wei_to_avax(spent_wei),
                wei_to_avax(refunded_wei)
            )
        };
        mission.result = Some(MissionResult {
            summary: summary.clone(),
            spent_avax: wei_to_avax(spent_wei),
            refunded_avax: wei_to_avax(refunded_wei),
        });
        mission.phase = if all_passed {
            MissionPhase::Refunded
        } else {
            MissionPhase::Error
        };
        mission.updated_at = iso_timestamp(self.now());
        if !all_passed {
            mission.error = Some("one or more tasks failed after exhausting retries".to_string());
        }

        let mut done = self.event(
            &mission_id,
            MercuryEventType::MissionCompleted,
            "system",
            summary.clone(),
        );
        done.data = serde_json::json!({
            "summary": summary,
            "spentAvax": wei_to_avax(spent_wei),
            "refundedAvax": wei_to_avax(refunded_wei)
        });
        self.emit(done);
        if !all_passed {
            let mut err_ev = self.event(
                &mission_id,
                MercuryEventType::MissionError,
                "system",
                "mission finished with failed task(s)",
            );
            err_ev.data = serde_json::json!({"error": "one or more tasks failed"});
            self.emit(err_ev);
        }

        Ok(mission)
    }

    /// Run a single task through the full bid/execute/verify/settle loop.
    /// Returns `(task_id, passed, functional_test)` where the functional test
    /// is carried from an audit task into the remediation task.
    #[allow(clippy::too_many_arguments)]
    async fn run_task(
        &self,
        mission: &mut Mission,
        task_plan: &PlannedTask,
        index: usize,
        contract_name: &str,
        original_source: &str,
        audit_test: Option<&str>,
        audit_functional: Option<&str>,
        research_report: Option<&str>,
    ) -> Result<(u64, bool, Option<String>), OrchestratorError> {
        let mission_id = mission.id.clone();
        let spec = task_spec(task_plan, original_source, research_report);
        let spec_hash = content_hash(&spec);

        let (task_id, receipt) = self
            .chain
            .create_task(
                mission.onchain_mission_id.unwrap_or(0),
                &self.cfg.verifier_address,
                &spec_hash,
                task_plan.max_budget_wei,
                task_plan.max_retries,
            )
            .await?;
        self.ledger(mission, MercuryEventType::TaskCreated, &receipt);
        let mut created = self.event(
            &mission_id,
            MercuryEventType::TaskCreated,
            "system",
            format!("Task {} created: {}", task_id, task_plan.title),
        );
        created.task_id = Some(task_id);
        created.chain = Some(receipt.chain);
        created.data = serde_json::json!({
            "taskId": task_id,
            "title": task_plan.title,
            "kind": kind_tag(task_plan.kind),
            "verifier": self.cfg.verifier_address,
            "maxBudgetAvax": wei_to_avax(task_plan.max_budget_wei),
            "maxRetries": task_plan.max_retries
        });
        self.emit(created);

        // Discover specialists and collect competing proposals.
        let mut candidates = self
            .chain
            .get_agents()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|a| {
                a.active
                    && a.role
                        .to_ascii_lowercase()
                        .contains(role_for_kind(task_plan.kind))
                    && !a.address.eq_ignore_ascii_case(&self.cfg.verifier_address)
                    && !a.address.eq_ignore_ascii_case(&self.cfg.buyer_address)
            })
            .collect::<Vec<_>>();
        candidates.sort_by(|a, b| {
            b.reputation_score
                .cmp(&a.reputation_score)
                .then_with(|| a.address.cmp(&b.address))
        });
        candidates.truncate(self.cfg.max_candidates);

        let mut discovered = self.event(
            &mission_id,
            MercuryEventType::AgentDiscovered,
            "system",
            format!("{} eligible specialist(s) discovered", candidates.len()),
        );
        discovered.task_id = Some(task_id);
        discovered.data = serde_json::json!({"agents": candidates});
        self.emit(discovered);

        let mut bids: Vec<(ProposalInfo, u128)> = Vec::new();
        for agent in &candidates {
            let (system, user) = self.agent_prompt(
                "bidder",
                task_plan.kind,
                &format!("{}:{}", kind_tag(task_plan.kind), agent.address),
                "Submit a competitive proposal for this task.",
                &format!(
                    "Task: {}\nSpec hash: {}\nYour base price: {} AVAX\nSeed: {}",
                    task_plan.title, spec_hash, agent.base_price_avax, spec_hash
                ),
            );
            let bid = match self.llm.complete_json(&system, &user).await {
                Ok(raw) => extract_json_object(&raw)
                    .ok()
                    .and_then(|j| serde_json::from_str::<BidOutput>(&j).ok())
                    .unwrap_or(BidOutput {
                        summary: String::new(),
                        price_avax: None,
                    }),
                Err(_) => BidOutput {
                    summary: String::new(),
                    price_avax: None,
                },
            };
            let base_wei = avax_to_wei(&agent.base_price_avax).unwrap_or(0);
            let factor = 0.7 + 0.5 * pseudo_rand(&format!("bid|{}|{}", spec_hash, agent.address));
            let fallback_price = (base_wei as f64 * factor) as u128;
            let price_wei = bid
                .price_avax
                .as_deref()
                .and_then(|p| avax_to_wei(p).ok())
                .unwrap_or(fallback_price)
                .clamp(1, task_plan.max_budget_wei);
            let proposal_hash = content_hash(&format!(
                "{}|{}|{}|{}",
                task_id, agent.address, price_wei, bid.summary
            ));
            let (proposal_id, receipt) = self
                .chain
                .submit_proposal(task_id, price_wei, &proposal_hash, &agent.address)
                .await?;
            self.ledger(mission, MercuryEventType::ProposalSubmitted, &receipt);
            let info = ProposalInfo {
                proposal_id,
                task_id,
                agent: agent.address.clone(),
                agent_name: agent.name.clone(),
                price_avax: wei_to_avax(price_wei),
                proposal_hash,
                summary: if bid.summary.is_empty() {
                    "deterministic fallback bid".to_string()
                } else {
                    bid.summary
                },
                accepted: false,
            };
            let mut ev = self.event(
                &mission_id,
                MercuryEventType::ProposalSubmitted,
                &agent.name,
                format!(
                    "{} proposes {} AVAX for task {}",
                    agent.name,
                    wei_to_avax(price_wei),
                    task_id
                ),
            );
            ev.task_id = Some(task_id);
            ev.chain = Some(receipt.chain);
            ev.data = serde_json::json!(info);
            self.emit(ev);
            bids.push((info, price_wei));
        }

        // Best bid: lowest price, then address, then proposal id — fully
        // deterministic tie-breaking.
        let best = bids
            .iter()
            .min_by(|(a, aw), (b, bw)| {
                aw.cmp(bw)
                    .then_with(|| a.agent.cmp(&b.agent))
                    .then_with(|| a.proposal_id.cmp(&b.proposal_id))
            })
            .map(|(p, _)| p.clone());

        let Some(best) = best else {
            let mut log = self.event(
                &mission_id,
                MercuryEventType::AgentLog,
                "system",
                format!("no eligible specialists for task {task_id}"),
            );
            log.task_id = Some(task_id);
            log.data = serde_json::json!({"level": "error", "text": "no eligible specialists"});
            self.emit(log);
            mission.tasks.push(TaskInfo {
                task_id,
                mission_id: mission.onchain_mission_id.unwrap_or(0),
                title: task_plan.title.clone(),
                kind: task_plan.kind,
                status: TaskStatus::Open,
                verifier: self.cfg.verifier_address.clone(),
                specialist: None,
                price_avax: None,
                max_budget_avax: wei_to_avax(task_plan.max_budget_wei),
                max_retries: task_plan.max_retries,
                retry_count: 0,
                proposals: bids.iter().map(|(p, _)| p.clone()).collect(),
                deliverables: Vec::new(),
                verifications: Vec::new(),
            });
            return Ok((task_id, false, None));
        };

        let receipt = self
            .chain
            .accept_proposal(task_id, best.proposal_id)
            .await?;
        self.ledger(mission, MercuryEventType::ProposalAccepted, &receipt);
        let mut proposal_records: Vec<ProposalInfo> = bids.iter().map(|(p, _)| p.clone()).collect();
        if let Some(p) = proposal_records
            .iter_mut()
            .find(|p| p.proposal_id == best.proposal_id)
        {
            p.accepted = true;
        }
        let mut accepted = self.event(
            &mission_id,
            MercuryEventType::ProposalAccepted,
            "buyer",
            format!(
                "Best bid accepted: {} at {} AVAX for task {}",
                best.agent_name, best.price_avax, task_id
            ),
        );
        accepted.task_id = Some(task_id);
        accepted.chain = Some(receipt.chain);
        accepted.data = serde_json::json!({
            "taskId": task_id,
            "proposalId": best.proposal_id,
            "specialist": best.agent,
            "priceAvax": best.price_avax
        });
        self.emit(accepted);

        let specialist = best.agent.clone();
        let specialist_name = best.agent_name.clone();

        // Attempt loop with onchain retry semantics: the escrow reopens a task
        // only while retryCount < maxRetries, so maxRetries attempts in total.
        let mut final_passed = false;
        let mut retry_count = 0u8;
        let mut deliverables: Vec<Deliverable> = Vec::new();
        let mut verifications: Vec<VerificationReport> = Vec::new();
        let mut last_notes = String::new();
        let mut last_finding: Option<Finding> = None;
        let mut carried_functional: Option<String> = None;

        for attempt in 1..=task_plan.max_retries {
            let mut started = self.event(
                &mission_id,
                MercuryEventType::TaskStarted,
                &specialist_name,
                format!(
                    "{} starts attempt {} on task {}",
                    specialist_name, attempt, task_id
                ),
            );
            started.task_id = Some(task_id);
            started.data = serde_json::json!({
                "taskId": task_id,
                "specialist": specialist,
                "attempt": attempt
            });
            self.emit(started);

            let execution = self
                .execute_task(
                    &mission_id,
                    task_id,
                    task_plan,
                    &specialist_name,
                    attempt,
                    contract_name,
                    original_source,
                    audit_test,
                    audit_functional,
                    research_report,
                    &last_notes,
                )
                .await;
            let execution = match execution {
                Ok(e) => e,
                Err(e) => {
                    let mut log = self.event(
                        &mission_id,
                        MercuryEventType::AgentLog,
                        &specialist_name,
                        format!("execution error on attempt {attempt}: {e}"),
                    );
                    log.task_id = Some(task_id);
                    log.data = serde_json::json!({"level": "error", "text": format!("{e}")});
                    self.emit(log);
                    last_notes = format!("execution error: {e}");
                    continue;
                }
            };
            let Execution {
                deliverable,
                evidence,
                functional_test,
                finding,
            } = execution;
            if functional_test.is_some() {
                carried_functional = functional_test;
            }
            if finding.is_some() {
                last_finding = finding;
            }

            let mut d = deliverable.clone();
            d.task_id = task_id;
            d.attempt = attempt;
            let receipt = self
                .chain
                .submit_deliverable(task_id, &d.deliverable_hash, &d.evidence_hash, &specialist)
                .await?;
            self.ledger(mission, MercuryEventType::DeliverableSubmitted, &receipt);
            let mut submitted = self.event(
                &mission_id,
                MercuryEventType::DeliverableSubmitted,
                &specialist_name,
                format!(
                    "Deliverable submitted for task {} (attempt {})",
                    task_id, attempt
                ),
            );
            submitted.task_id = Some(task_id);
            submitted.chain = Some(receipt.chain);
            submitted.data = serde_json::json!(d);
            self.emit(submitted);
            deliverables.push(d);

            // Independent verification; an unavailable verification engine
            // degrades to a deterministic failed report so the escrow settles
            // the attempt instead of the mission stalling.
            mission.phase = MissionPhase::Verifying;
            let report = match self
                .verify_evidence(&mission_id, task_id, attempt, evidence)
                .await
            {
                Ok(r) => r,
                Err(e) => degraded_report(task_id, attempt, &e.to_string()),
            };
            for chunk in chunk_text(&report.output, 1200) {
                let mut out = self.event(
                    &mission_id,
                    MercuryEventType::VerificationOutput,
                    "verifier",
                    "verification output",
                );
                out.task_id = Some(task_id);
                out.data =
                    serde_json::json!({"taskId": task_id, "attempt": attempt, "chunk": chunk});
                self.emit(out);
            }
            let mut completed = self.event(
                &mission_id,
                MercuryEventType::VerificationCompleted,
                "verifier",
                format!(
                    "Verification {} for task {} (attempt {})",
                    if report.passed { "passed" } else { "failed" },
                    task_id,
                    attempt
                ),
            );
            completed.task_id = Some(task_id);
            completed.data = serde_json::json!(report);
            self.emit(completed);
            verifications.push(report.clone());
            last_notes = report.notes.clone();

            // Settle onchain.
            let receipt = self
                .chain
                .verify_and_settle(
                    task_id,
                    report.passed,
                    &report.verification_hash,
                    &report.notes,
                )
                .await?;
            self.ledger(mission, MercuryEventType::TaskSettled, &receipt);
            let view = self.chain.get_task(task_id).await.unwrap_or(None);
            retry_count = view.map(|t| t.retry_count).unwrap_or(retry_count);
            final_passed = report.passed;

            let mut settled = self.event(
                &mission_id,
                MercuryEventType::TaskSettled,
                "verifier",
                if report.passed {
                    format!(
                        "Verification passed, {} AVAX released to {}",
                        best.price_avax, specialist_name
                    )
                } else {
                    format!(
                        "Verification failed for task {} (attempt {})",
                        task_id, attempt
                    )
                },
            );
            settled.task_id = Some(task_id);
            settled.chain = Some(receipt.chain);
            settled.data = serde_json::json!({
                "taskId": task_id,
                "specialist": specialist,
                "passed": report.passed,
                "paidAvax": if report.passed { best.price_avax.clone() } else { "0".to_string() }
            });
            self.emit(settled);

            if let Ok(Some(agent)) = self.chain.get_agent(&specialist).await {
                let mut rep = self.event(
                    &mission_id,
                    MercuryEventType::ReputationUpdated,
                    "system",
                    format!(
                        "{} reputation now {} (completed {}, failed {})",
                        specialist_name,
                        agent.reputation_score,
                        agent.completed_jobs,
                        agent.failed_jobs
                    ),
                );
                rep.task_id = Some(task_id);
                rep.data = serde_json::json!({
                    "agent": agent.address,
                    "reputationScore": agent.reputation_score,
                    "completedJobs": agent.completed_jobs,
                    "failedJobs": agent.failed_jobs
                });
                self.emit(rep);
            }

            if final_passed {
                break;
            }
            if attempt < task_plan.max_retries {
                let mut retry = self.event(
                    &mission_id,
                    MercuryEventType::TaskRetry,
                    "verifier",
                    format!(
                        "Task {} reopens for retry ({}/{})",
                        task_id, attempt, task_plan.max_retries
                    ),
                );
                retry.task_id = Some(task_id);
                retry.data = serde_json::json!({
                    "taskId": task_id,
                    "retryCount": attempt,
                    "maxRetries": task_plan.max_retries
                });
                self.emit(retry);
            }
        }

        let status = if final_passed {
            TaskStatus::Completed
        } else {
            TaskStatus::Failed
        };
        mission.tasks.push(TaskInfo {
            task_id,
            mission_id: mission.onchain_mission_id.unwrap_or(0),
            title: task_plan.title.clone(),
            kind: task_plan.kind,
            status: status.clone(),
            verifier: self.cfg.verifier_address.clone(),
            specialist: Some(specialist.clone()),
            price_avax: Some(best.price_avax.clone()),
            max_budget_avax: wei_to_avax(task_plan.max_budget_wei),
            max_retries: task_plan.max_retries,
            retry_count,
            proposals: proposal_records,
            deliverables,
            verifications,
        });

        // Record the finding produced by the audit task, if any.
        if let Some(mut f) = last_finding {
            f.proven = final_passed;
            mission.findings.push(f);
        }
        let _ = index;
        Ok((task_id, final_passed, carried_functional))
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_task(
        &self,
        mission_id: &str,
        task_id: u64,
        task_plan: &PlannedTask,
        specialist_name: &str,
        attempt: u8,
        contract_name: &str,
        original_source: &str,
        audit_test: Option<&str>,
        audit_functional: Option<&str>,
        research_report: Option<&str>,
        retry_note: &str,
    ) -> Result<Execution, OrchestratorError> {
        let target = target_id_of(contract_name);
        let (system, mut user) = self.agent_prompt(
            agent_tag_for_kind(task_plan.kind),
            task_plan.kind,
            &target,
            &task_plan.brief,
            "",
        );
        match task_plan.kind {
            TaskKind::Audit => {
                user.push_str(&format!(
                    "\nTarget contract source:\n```solidity\n{original_source}\n```\n"
                ));
                if !retry_note.is_empty() {
                    user.push_str(&format!("\nPrevious verification notes: {retry_note}\n"));
                }
                self.log_llm(
                    mission_id,
                    task_id,
                    specialist_name,
                    "auditor analyzing the target",
                );
                let raw = self.llm.complete_json(&system, &user).await?;
                let json = extract_json_object(&raw)?;
                let output: AuditorOutput = serde_json::from_str(&json)
                    .map_err(|e| LlmError::Parse(format!("auditor output: {e}")))?;
                let severity = severity_of(&output.severity);
                let finding_id = format!("f_{:02}", task_id);
                let mut finding = self.event(
                    mission_id,
                    MercuryEventType::FindingReported,
                    specialist_name,
                    format!("Finding reported: {}", output.title),
                );
                finding.task_id = Some(task_id);
                finding.data = serde_json::json!({
                    "id": finding_id,
                    "title": output.title,
                    "severity": serde_json::to_value(severity).unwrap_or_default(),
                    "description": output.description,
                    "invariant": output.invariant,
                    "proven": false,
                    "remediated": false
                });
                self.emit(finding);
                let typed_finding = Finding {
                    id: finding_id,
                    title: output.title.clone(),
                    severity,
                    description: output.description.clone(),
                    invariant: output.invariant.clone(),
                    proven: false,
                    remediated: false,
                };
                let deliverable = Deliverable {
                    task_id,
                    kind: "test".to_string(),
                    title: format!("Invariant test: {}", output.invariant),
                    content: output.test_source.clone(),
                    language: Some("solidity".to_string()),
                    deliverable_hash: content_hash(&format!(
                        "test|{}|{}",
                        task_id, output.test_source
                    )),
                    evidence_hash: content_hash(&output.test_source),
                    attempt,
                };
                Ok(Execution {
                    deliverable,
                    evidence: TaskEvidence::AuditProve {
                        original: original_source.to_string(),
                        contract_name: contract_name.to_string(),
                        test: output.test_source,
                        functional_test: output.functional_test.clone(),
                    },
                    functional_test: output.functional_test,
                    finding: Some(typed_finding),
                })
            }
            TaskKind::Remediate => {
                let test = audit_test.ok_or_else(|| {
                    OrchestratorError::Internal("remediation requires the audit test".into())
                })?;
                user.push_str(&format!(
                    "\nOriginal contract source:\n```solidity\n{original_source}\n```\nInvariant test that must keep failing on the original:\n```solidity\n{test}\n```\n"
                ));
                if !retry_note.is_empty() {
                    user.push_str(&format!("\nPrevious verification notes: {retry_note}\n"));
                }
                self.log_llm(
                    mission_id,
                    task_id,
                    specialist_name,
                    "patcher drafting the minimal fix",
                );
                let raw = self.llm.complete_json(&system, &user).await?;
                let json = extract_json_object(&raw)?;
                let output: PatcherOutput = serde_json::from_str(&json)
                    .map_err(|e| LlmError::Parse(format!("patcher output: {e}")))?;
                let mut remediation = self.event(
                    mission_id,
                    MercuryEventType::RemediationProposed,
                    specialist_name,
                    "Remediation patch proposed",
                );
                remediation.task_id = Some(task_id);
                remediation.data = serde_json::json!({
                    "taskId": task_id,
                    "findingId": format!("f_{:02}", task_id.saturating_sub(1)),
                    "diff": output.diff,
                    "patchedSource": output.patched_source
                });
                self.emit(remediation);
                let deliverable = Deliverable {
                    task_id,
                    kind: "patch".to_string(),
                    title: "Minimal remediation patch".to_string(),
                    content: output.patched_source.clone(),
                    language: Some("solidity".to_string()),
                    deliverable_hash: content_hash(&format!(
                        "patch|{task_id}|{}",
                        output.patched_source
                    )),
                    evidence_hash: content_hash(&output.patched_source),
                    attempt,
                };
                Ok(Execution {
                    deliverable,
                    evidence: TaskEvidence::Remediate {
                        original: original_source.to_string(),
                        contract_name: contract_name.to_string(),
                        test: test.to_string(),
                        functional_test: audit_functional.map(|s| s.to_string()),
                        patched: output.patched_source,
                    },
                    functional_test: None,
                    finding: None,
                })
            }
            TaskKind::Research => {
                if !retry_note.is_empty() {
                    user.push_str(&format!("\nPrevious verification notes: {retry_note}\n"));
                }
                self.log_llm(
                    mission_id,
                    task_id,
                    specialist_name,
                    "researcher compiling the report",
                );
                let raw = self.llm.complete_json(&system, &user).await?;
                let json = extract_json_object(&raw)?;
                let output: ResearcherOutput = serde_json::from_str(&json)
                    .map_err(|e| LlmError::Parse(format!("researcher output: {e}")))?;
                self.log_llm(
                    mission_id,
                    task_id,
                    specialist_name,
                    &format!(
                        "report compiled with {} competitor finding(s)",
                        output.findings.len()
                    ),
                );
                let deliverable = Deliverable {
                    task_id,
                    kind: "report".to_string(),
                    title: "Competitive research report".to_string(),
                    content: output.report.clone(),
                    language: Some("markdown".to_string()),
                    deliverable_hash: content_hash(&format!("report|{task_id}|{}", output.report)),
                    evidence_hash: content_hash(&output.report),
                    attempt,
                };
                let v = verifier::MissionVerification::new(
                    task_id as u32,
                    attempt,
                    verifier::DeliverableKind::Report,
                    &output.report,
                )
                .with_min_length(400)
                .with_must_contain(&["# "]);
                Ok(Execution {
                    deliverable,
                    evidence: TaskEvidence::Mission { v },
                    functional_test: None,
                    finding: None,
                })
            }
            TaskKind::Develop => {
                if !retry_note.is_empty() {
                    user.push_str(&format!("\nPrevious verification notes: {retry_note}\n"));
                }
                if let Some(report) = research_report {
                    user.push_str(&format!("\nResearch to build from:\n{report}\n"));
                }
                self.log_llm(
                    mission_id,
                    task_id,
                    specialist_name,
                    "developer building the artifact",
                );
                let raw = self.llm.complete_json(&system, &user).await?;
                let json = extract_json_object(&raw)?;
                let output: DeveloperOutput = serde_json::from_str(&json)
                    .map_err(|e| LlmError::Parse(format!("developer output: {e}")))?;
                self.log_llm(
                    mission_id,
                    task_id,
                    specialist_name,
                    &format!("artifact built with {} file(s)", output.files.len()),
                );
                let is_html = output
                    .artifact
                    .trim_start()
                    .to_ascii_lowercase()
                    .starts_with("<!doctype html")
                    || output.artifact.to_ascii_lowercase().contains("<html");
                let deliverable = Deliverable {
                    task_id,
                    kind: "artifact".to_string(),
                    title: output.summary.clone(),
                    content: output.artifact.clone(),
                    language: Some(if is_html {
                        "html".to_string()
                    } else {
                        "text".to_string()
                    }),
                    deliverable_hash: content_hash(&format!(
                        "artifact|{task_id}|{}",
                        output.artifact
                    )),
                    evidence_hash: content_hash(&output.artifact),
                    attempt,
                };
                let v = verifier::MissionVerification::new(
                    task_id as u32,
                    attempt,
                    verifier::DeliverableKind::Html,
                    &output.artifact,
                )
                .with_min_length(200);
                Ok(Execution {
                    deliverable,
                    evidence: TaskEvidence::Mission { v },
                    functional_test: None,
                    finding: None,
                })
            }
            TaskKind::Verify => Err(OrchestratorError::Internal(
                "verify is performed by the independent verifier, not a bidding task".into(),
            )),
        }
    }

    fn log_llm(&self, mission_id: &str, task_id: u64, specialist: &str, text: &str) {
        let mut ev = self.event(
            mission_id,
            MercuryEventType::AgentLog,
            specialist,
            format!("{specialist}: {text}"),
        );
        ev.task_id = Some(task_id);
        ev.data = serde_json::json!({"taskId": task_id, "level": "info", "text": text});
        self.emit(ev);
    }

    /// Run the deterministic verification engine for one attempt.
    async fn verify_evidence(
        &self,
        mission_id: &str,
        task_id: u64,
        attempt: u8,
        evidence: TaskEvidence,
    ) -> Result<VerificationReport, OrchestratorError> {
        match evidence {
            TaskEvidence::AuditProve {
                original,
                contract_name,
                test,
                functional_test,
            } => {
                self.log_llm(
                    mission_id,
                    task_id,
                    "verifier",
                    "running the invariant test on the original contract",
                );
                let input = verifier::AuditVerification::new(
                    task_id as u32,
                    attempt,
                    &contract_name,
                    &original,
                    &test,
                );
                let input = if let Some(ft) = functional_test {
                    input.with_functional_test(&ft)
                } else {
                    input
                };
                let report = tokio::task::spawn_blocking(move || verifier::verify_audit(&input))
                    .await
                    .map_err(|e| OrchestratorError::Internal(e.to_string()))??;
                Ok(report)
            }
            TaskEvidence::Remediate {
                original,
                contract_name,
                test,
                functional_test,
                patched,
            } => {
                self.log_llm(
                    mission_id,
                    task_id,
                    "verifier",
                    "re-running the invariant test on the patched contract",
                );
                let input = verifier::AuditVerification::new(
                    task_id as u32,
                    attempt,
                    &contract_name,
                    &original,
                    &test,
                )
                .with_patch(&patched);
                let input = if let Some(ft) = functional_test {
                    input.with_functional_test(&ft)
                } else {
                    input
                };
                let report = tokio::task::spawn_blocking(move || verifier::verify_audit(&input))
                    .await
                    .map_err(|e| OrchestratorError::Internal(e.to_string()))??;
                Ok(report)
            }
            TaskEvidence::Mission { v } => {
                self.log_llm(
                    mission_id,
                    task_id,
                    "verifier",
                    "running deterministic deliverable checks",
                );
                let report = tokio::task::spawn_blocking(move || verifier::verify_mission(&v))
                    .await
                    .map_err(|e| OrchestratorError::Internal(e.to_string()))??;
                Ok(report)
            }
        }
    }
}

/// Convenience entry point: environment-driven orchestrator, events broadcast
/// for WebSocket consumers.
pub async fn run_mission(
    req: CreateMissionRequest,
) -> Result<(Mission, Arc<BroadcastSink>), OrchestratorError> {
    let sink = Arc::new(BroadcastSink::new(1024));
    let orchestrator = Orchestrator::from_env(sink.clone());
    let mission = orchestrator.run(req).await?;
    Ok((mission, sink))
}

fn chunk_text(text: &str, max: usize) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    text.chars()
        .collect::<Vec<_>>()
        .chunks(max)
        .map(|c| c.iter().collect())
        .collect()
}

/// Deterministic failed report used when the verification engine itself is
/// unavailable (e.g. no local EVM runner), so the escrow still settles the
/// attempt instead of the mission stalling.
fn degraded_report(task_id: u64, attempt: u8, message: &str) -> VerificationReport {
    VerificationReport {
        task_id: task_id as u32,
        passed: false,
        kind: VerificationKind::Forge,
        command: "verification-engine".to_string(),
        exit_code: Some(1),
        output: message.to_string(),
        checks: vec![verifier::CheckResult::fail(
            "verification_engine",
            message.to_string(),
        )],
        verification_hash: content_hash(&format!("degraded|{task_id}|{attempt}|{message}")),
        notes: format!("verification engine unavailable: {message}"),
        attempt,
    }
}

fn task_spec(task: &PlannedTask, original_source: &str, research: Option<&str>) -> String {
    let mut spec = format!(
        "title: {}\nkind: {}\nbrief: {}\n",
        task.title,
        kind_tag(task.kind),
        task.brief
    );
    if !original_source.is_empty() {
        spec.push_str(&format!("source hash: {}\n", content_hash(original_source)));
    }
    if let Some(r) = research {
        spec.push_str(&format!("research hash: {}\n", content_hash(r)));
    }
    spec
}

/// Infer the first contract name from Solidity source ("contract Foo ...").
pub fn infer_contract_name(source: &str) -> String {
    for line in source.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("contract ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                return name;
            }
        }
    }
    "Target".to_string()
}

fn target_id_of(contract_name: &str) -> String {
    match contract_name {
        "AccessControlVault" => "access-control-vault".to_string(),
        "AccountingPool" => "accounting-pool".to_string(),
        "TreasuryVault" => "treasury-vault".to_string(),
        other => format!("custom:{other}"),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> MercuryConfig {
        MercuryConfig {
            rpc_url: crate::config::FUJI_RPC_URL.into(),
            chain_id: crate::config::FUJI_CHAIN_ID,
            registry_address: String::new(),
            escrow_address: String::new(),
            buyer_key: None,
            researcher_key: None,
            developer_key: None,
            verifier_key: None,
            verifier_address: "0x375D6b9161C1Cd82129d2AE989a162E4B7084809".into(),
            buyer_address: "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8".into(),
            llm_provider: "deterministic".into(),
            openai_key: None,
            openai_base: "https://api.openai.com/v1".into(),
            openai_model: "gpt-4o-mini".into(),
            deepseek_key: None,
            deepseek_base: "https://api.deepseek.com".into(),
            deepseek_model: "deepseek-chat".into(),
            json_mode: true,
            max_candidates: 4,
            deadline_minutes: 60,
            default_max_retries: 1,
            simulate_only: true,
        }
    }

    fn sim_orchestrator() -> (Orchestrator, Arc<VecSink>) {
        let cfg = test_config();
        let chain = Arc::new(SimulatedChain::seeded(
            &cfg.buyer_address,
            &cfg.verifier_address,
        ));
        let llm = Arc::new(LlmRouter::new(None));
        let sink = Arc::new(VSink::default());
        let orch = Orchestrator::with_parts(cfg, chain, llm, sink.clone(), || 1_750_000_000);
        (orch, sink)
    }

    type VSink = VecSink;

    // --- units ---

    #[test]
    fn avax_wei_round_trip() {
        assert_eq!(avax_to_wei("1").unwrap(), 1_000_000_000_000_000_000);
        assert_eq!(avax_to_wei("0.1").unwrap(), 100_000_000_000_000_000);
        assert_eq!(avax_to_wei("0.000000000000000001").unwrap(), 1);
        assert_eq!(wei_to_avax(1_000_000_000_000_000_000), "1");
        assert_eq!(wei_to_avax(100_000_000_000_000_000), "0.1");
        assert_eq!(wei_to_avax(1), "0.000000000000000001");
        assert!(avax_to_wei("-1").is_err());
        assert!(avax_to_wei("").is_err());
        assert!(avax_to_wei("0.0000000000000000001").is_err());
    }

    #[test]
    fn pseudo_rand_is_deterministic_and_bounded() {
        let a = pseudo_rand("bid|seed");
        let b = pseudo_rand("bid|seed");
        assert_eq!(a, b);
        assert!((0.0..1.0).contains(&a));
        assert_ne!(a, pseudo_rand("bid|other"));
    }

    // --- rlp ---

    #[test]
    fn rlp_known_vector_dog() {
        assert_eq!(rlp_bytes(b"dog"), vec![0x83, b'd', b'o', b'g']);
        assert_eq!(rlp_uint(0x0f), vec![0x0f]);
        assert_eq!(rlp_uint(0), Vec::<u8>::new());
        assert_eq!(rlp_uint(1024), vec![0x82, 0x04, 0x00]);
        // list("cat", "dog") from the RLP spec
        let list = rlp_list(&[rlp_bytes(b"cat"), rlp_bytes(b"dog")]);
        assert_eq!(
            list,
            vec![0xc8, 0x83, b'c', b'a', b't', 0x83, b'd', b'o', b'g']
        );
    }

    #[test]
    fn sign_legacy_tx_rlp_list_has_nine_items() {
        let signer =
            Signer::from_private_key("0x0000000000000000000000000000000000000000000000000000000000000001")
                .unwrap();
        let chain_id = 43_113u64; // Avalanche Fuji
        let raw = signer
            .sign_legacy_tx(
                chain_id,
                7,
                30_000_000_000,
                21_000,
                "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8",
                1_000_000_000_000_000_000,
                &[],
            )
            .unwrap();

        // Parse the outer RLP list and collect its raw item slices.
        let (items, consumed) = decode_rlp_list_items(&raw);
        assert_eq!(consumed, raw.len(), "trailing bytes after RLP list");
        assert_eq!(items.len(), 9, "legacy tx RLP list must have 9 elements");

        // Fields 0..=5 are nonce, gasPrice, gas, to, value, data.
        assert_eq!(items[0], vec![0x07]);
        assert_eq!(items[3].len(), 21); // 0x94 + 20-byte address
        // v is EIP-155 encoded for Fuji.
        let v = decode_rlp_uint(&items[6]);
        assert!(
            v == chain_id * 2 + 35 || v == chain_id * 2 + 36,
            "unexpected EIP-155 v: {v}"
        );
        // r and s are canonical RLP integers (no leading zero byte).
        for item in &items[7..=8] {
            assert!(!item.is_empty());
            let payload = if item[0] < 0x80 {
                &item[..]
            } else {
                &item[1..]
            };
            assert!(!payload.is_empty());
            assert_ne!(payload[0], 0x00, "non-canonical leading zero in r/s");
        }
    }

    /// Split an RLP list into the raw encodings of its items, returning
    /// `(items, total_bytes_consumed)`.
    fn decode_rlp_list_items(encoded: &[u8]) -> (Vec<Vec<u8>>, usize) {
        let first = encoded[0];
        let (payload_len, mut pos) = match first {
            0xc0..=0xf7 => ((first - 0xc0) as usize, 1),
            0xf8..=0xff => {
                let len_bytes = (first - 0xf7) as usize;
                let len = encoded[1..1 + len_bytes]
                    .iter()
                    .fold(0usize, |acc, b| (acc << 8) | *b as usize);
                (len, 1 + len_bytes)
            }
            _ => panic!("expected RLP list"),
        };
        let mut items = Vec::new();
        let end = pos + payload_len;
        while pos < end {
            let item_len = rlp_item_length(&encoded[pos..]);
            items.push(encoded[pos..pos + item_len].to_vec());
            pos += item_len;
        }
        (items, pos)
    }

    fn rlp_item_length(item: &[u8]) -> usize {
        let prefix = item[0];
        match prefix {
            0x00..=0x7f => 1,
            0x80..=0xb7 => 1 + (prefix - 0x80) as usize,
            0xb8..=0xbf => {
                let len_bytes = (prefix - 0xb7) as usize;
                1 + len_bytes + item[1..1 + len_bytes].iter().fold(0usize, |acc, b| (acc << 8) | *b as usize)
            }
            _ => panic!("nested list not expected in legacy tx fields"),
        }
    }

    fn decode_rlp_uint(item: &[u8]) -> u64 {
        let payload = match item[0] {
            0x00..=0x7f => item,
            0x80..=0xb7 => &item[1..],
            _ => panic!("unexpected RLP integer encoding"),
        };
        payload.iter().fold(0u64, |acc, b| (acc << 8) | *b as u64)
    }

    // --- abi ---

    #[test]
    fn abi_selector_known_vectors() {
        assert_eq!(
            hex_encode(&selector("transfer(address,uint256)")),
            "a9059cbb"
        );
        assert_eq!(hex_encode(&selector("balanceOf(address)")), "70a08231");
    }

    /// Every signature the engine encodes must resolve to the selector of the
    /// deployed Fuji (43113) contracts: MercuryRegistry
    /// `0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6` and MercuryEscrow
    /// `0xa40Eba23edafa19122d79A25C8b655D82d3AFA33`. The expected selectors
    /// below are keccak256 hashes of the deployed ABIs (the deployed runtime
    /// code matches `contracts/out/*.json`; the escrow differs only in the
    /// inlined immutable registry address).
    #[test]
    fn fuji_contract_selectors_match_deployed_abi() {
        const DEPLOYED: &[(&str, &str)] = &[
            // MercuryRegistry
            ("agentCount()", "b7dc1284"),
            ("getAgent(address)", "fb3551ff"),
            ("getAgentAddresses()", "770ed817"),
            // MercuryEscrow
            ("acceptProposal(uint256,uint256)", "e1e1d5ca"),
            ("createMission(string,bytes32,uint256)", "5651a2aa"),
            (
                "createTask(uint256,address,bytes32,uint256,uint8)",
                "366ffd43",
            ),
            ("getMission(uint256)", "eb2b94b5"),
            ("getTask(uint256)", "1d65e77e"),
            ("missionCount()", "ff9c08fa"),
            ("proposalCount()", "da35c664"),
            ("refundUnusedBudget(uint256)", "9b051a9e"),
            ("submitDeliverable(uint256,bytes32,bytes32)", "74e7678b"),
            ("submitProposal(uint256,uint256,bytes32)", "8993c0cb"),
            ("taskCount()", "b6cb58a5"),
            ("verifyAndSettle(uint256,bool,bytes32,string)", "40ec31e6"),
        ];
        for (signature, expected) in DEPLOYED {
            assert_eq!(
                hex_encode(&selector(signature)),
                *expected,
                "selector mismatch for {signature}"
            );
        }
    }

    #[test]
    fn fuji_chain_id_default_is_43113() {
        assert_eq!(crate::config::FUJI_CHAIN_ID, 43113);
        assert_eq!(format!("{:#x}", crate::config::FUJI_CHAIN_ID), "0xa869");
        assert_eq!(
            crate::config::FUJI_RPC_URL,
            "https://api.avax-test.network/ext/bc/C/rpc"
        );
        // CHAIN_ID falls back to Fuji when unset, empty, or unparsable.
        assert_eq!(chain_id_or_fuji(None), 43113);
        assert_eq!(chain_id_or_fuji(Some(String::new())), 43113);
        assert_eq!(chain_id_or_fuji(Some("not-a-number".to_string())), 43113);
        // An explicit override wins.
        assert_eq!(chain_id_or_fuji(Some("43114".to_string())), 43114);
    }

    /// Decode helpers operate on call results (no selector); strip the
    /// 4-byte selector from encoded calldata before decoding arguments.
    fn args_hex(calldata: &[u8]) -> String {
        format!("0x{}", hex_encode(&calldata[4..]))
    }

    #[test]
    fn abi_encode_decode_round_trip() {
        let calldata = encode_call(
            "verifyAndSettle(uint256,bool,bytes32,string)",
            &[
                AbiArg::Uint(3),
                AbiArg::Bool(true),
                AbiArg::Bytes32(content_hash("evidence")),
                AbiArg::String("all checks passed".to_string()),
            ],
        )
        .unwrap();
        let hex = args_hex(&calldata);
        assert_eq!(decode_uint(&hex, 0).unwrap(), 3);
        assert!(decode_bool(&hex, 1).unwrap());
        assert_eq!(decode_bytes32(&hex, 2).unwrap(), content_hash("evidence"));
        assert_eq!(decode_string(&hex, 3).unwrap(), "all checks passed");
    }

    #[test]
    fn abi_address_padding() {
        let calldata = encode_call(
            "getAgent(address)",
            &[AbiArg::Address(
                "0x593E9e246277a413CaD5A1fc4cD87391604461aB".into(),
            )],
        )
        .unwrap();
        let hex = args_hex(&calldata);
        assert_eq!(
            decode_address(&hex, 0).unwrap(),
            "0x593e9e246277a413cad5a1fc4cd87391604461ab"
        );
    }

    // --- signing ---

    #[test]
    fn signer_derives_known_address() {
        // Private key 1 has the well-known address below.
        let signer = Signer::from_private_key(
            "0x0000000000000000000000000000000000000000000000000000000000000001",
        )
        .unwrap();
        assert_eq!(signer.address, "0x7e5f4552091a69125d5dfcb7b8c2659029395bdf");
    }

    #[test]
    fn signer_produces_valid_legacy_transaction() {
        use k256::ecdsa::signature::hazmat::PrehashVerifier;
        let signer = Signer::from_private_key(
            "0x4c0883a69102937d6231471b5dbb6204fe5129617082792ae468d01a3f362318",
        )
        .unwrap();
        let to = "0x3535353535353535353535353535353535353535";
        let raw = signer
            .sign_legacy_tx(1, 9, 20_000_000_000, 21_000, to, 1_000_000_000, &[])
            .unwrap();
        // RLP envelope: signed list, length < 56.
        assert_eq!(raw[0] & 0xc0, 0xc0);
        // The unsigned fields hash to the signing digest; the signature
        // recovered from the payload must match the signer's public key.
        let fields = vec![
            rlp_uint(9),
            rlp_uint(20_000_000_000),
            rlp_uint(21_000),
            rlp_bytes(&hex_decode(to).unwrap()),
            rlp_uint(1_000_000_000),
            rlp_bytes(&[]),
            rlp_uint(1),
            rlp_bytes(&[]),
            rlp_bytes(&[]),
        ];
        let digest = Keccak256::new_with_prefix(rlp_list(&fields));
        let (sig, recid) = signer.key.sign_digest_recoverable(digest.clone()).unwrap();
        assert!(
            signer
                .key
                .verifying_key()
                .verify_prehash(&digest.clone().finalize(), &sig)
                .is_ok()
        );
        let recovered =
            k256::ecdsa::VerifyingKey::recover_from_digest(digest, &sig, recid).unwrap();
        assert_eq!(recovered, *signer.key.verifying_key());
        // The signed payload ends with the encoded v, r, s fields.
        let sig_bytes = sig.to_bytes();
        let tail = format!(
            "{}{}",
            hex_encode(&rlp_uint_bytes(&sig_bytes[..32])),
            hex_encode(&rlp_uint_bytes(&sig_bytes[32..]))
        );
        assert!(hex_encode(&raw).ends_with(&tail));
    }

    // --- simulated chain ---

    #[tokio::test]
    async fn simulated_chain_full_escrow_lifecycle() {
        let chain = SimulatedChain::seeded(
            "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8",
            "0x375D6b9161C1Cd82129d2AE989a162E4B7084809",
        );
        let (mission_id, receipt) = chain
            .create_mission(
                "demo",
                &content_hash("prompt"),
                2_000_000_000,
                avax_to_wei("1").unwrap(),
            )
            .await
            .unwrap();
        assert!(receipt.chain.simulated);
        assert_eq!(mission_id, 1);

        // maxRetries = 2: fail once, reopen, then pass.
        let (task_id, _) = chain
            .create_task(
                mission_id,
                "0x375D6b9161C1Cd82129d2AE989a162E4B7084809",
                &content_hash("spec"),
                avax_to_wei("0.5").unwrap(),
                2,
            )
            .await
            .unwrap();
        let agent = "0x593E9e246277a413CaD5A1fc4cD87391604461aB";
        let (proposal_id, _) = chain
            .submit_proposal(
                task_id,
                avax_to_wei("0.1").unwrap(),
                &content_hash("p"),
                agent,
            )
            .await
            .unwrap();
        chain.accept_proposal(task_id, proposal_id).await.unwrap();
        chain
            .submit_deliverable(task_id, &content_hash("d"), &content_hash("e"), agent)
            .await
            .unwrap();

        // Fail once: the task reopens for the same specialist.
        chain
            .verify_and_settle(task_id, false, &content_hash("v"), "no")
            .await
            .unwrap();
        let view = chain.get_task(task_id).await.unwrap().unwrap();
        assert_eq!(view.status, TaskStatus::Assigned);
        assert_eq!(view.retry_count, 1);

        chain
            .submit_deliverable(task_id, &content_hash("d2"), &content_hash("e2"), agent)
            .await
            .unwrap();
        chain
            .verify_and_settle(task_id, true, &content_hash("v2"), "yes")
            .await
            .unwrap();
        let view = chain.get_task(task_id).await.unwrap().unwrap();
        assert_eq!(view.status, TaskStatus::Completed);

        let info = chain.get_agent(agent).await.unwrap().unwrap();
        assert_eq!(info.reputation_score, INITIAL_REPUTATION + PASS_BONUS);
        assert_eq!(info.completed_jobs, 5);

        let refund = chain.refund_unused_budget(mission_id).await.unwrap();
        assert_eq!(refund.value_wei, avax_to_wei("0.9").unwrap());
    }

    #[tokio::test]
    async fn simulated_chain_exhausted_retries_fail_task() {
        let chain = SimulatedChain::seeded(
            "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8",
            "0x375D6b9161C1Cd82129d2AE989a162E4B7084809",
        );
        let (mission_id, _) = chain
            .create_mission(
                "demo",
                &content_hash("p"),
                2_000_000_000,
                avax_to_wei("1").unwrap(),
            )
            .await
            .unwrap();
        // maxRetries = 1: a single failed verification fails the task.
        let (task_id, _) = chain
            .create_task(
                mission_id,
                "0x375D6b9161C1Cd82129d2AE989a162E4B7084809",
                &content_hash("s"),
                avax_to_wei("0.5").unwrap(),
                1,
            )
            .await
            .unwrap();
        let agent = "0x593E9e246277a413CaD5A1fc4cD87391604461aB";
        let (proposal_id, _) = chain
            .submit_proposal(
                task_id,
                avax_to_wei("0.1").unwrap(),
                &content_hash("p"),
                agent,
            )
            .await
            .unwrap();
        chain.accept_proposal(task_id, proposal_id).await.unwrap();
        chain
            .submit_deliverable(task_id, &content_hash("d"), &content_hash("e"), agent)
            .await
            .unwrap();
        chain
            .verify_and_settle(task_id, false, &content_hash("v"), "no")
            .await
            .unwrap();
        let view = chain.get_task(task_id).await.unwrap().unwrap();
        assert_eq!(view.status, TaskStatus::Failed);
        let info = chain.get_agent(agent).await.unwrap().unwrap();
        assert_eq!(info.reputation_score, INITIAL_REPUTATION - FAIL_PENALTY);
        // Full budget returns to the buyer.
        let refund = chain.refund_unused_budget(mission_id).await.unwrap();
        assert_eq!(refund.value_wei, avax_to_wei("1").unwrap());
    }

    // --- deterministic banks ---

    #[test]
    fn deterministic_auditor_bank_covers_all_presets() {
        for (agent, kind, target) in [
            ("auditor", "audit", "access-control-vault"),
            ("auditor", "audit", "accounting-pool"),
            ("auditor", "audit", "treasury-vault"),
        ] {
            let raw = deterministic_bank(agent, kind, target, "");
            let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
            let test = v["testSource"].as_str().unwrap();
            assert!(
                test.contains("test_invariant"),
                "missing invariant test for {target}"
            );
            assert!(v["functionalTest"].as_str().is_some_and(|s| !s.is_empty()));
        }
    }

    #[test]
    fn deterministic_auditor_bank_treasury_vault_targets_withdraw() {
        let raw = deterministic_bank("auditor", "audit", "treasury-vault", "");
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert!(v["title"].as_str().unwrap().contains("withdraw"));
        assert_eq!(
            v["invariant"].as_str().unwrap(),
            "Only the owner can move funds out of the vault"
        );
        let test = v["testSource"].as_str().unwrap();
        assert!(test.contains("import {TreasuryVault} from \"../src/TreasuryVault.sol\""));
        assert!(test.contains("test_invariant_onlyOwnerCanWithdraw"));
        assert!(test.contains("vault.withdraw"));
        let functional = v["functionalTest"].as_str().unwrap();
        assert!(functional.contains("test_ownerCanWithdraw"));
        assert!(functional.contains("test_depositAccepted"));
    }

    #[test]
    fn deterministic_patcher_bank_produces_real_fixes() {
        let raw = deterministic_bank("patcher", "remediate", "access-control-vault", "");
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let patch = v["patchedSource"].as_str().unwrap();
        assert!(patch.contains("NotOwner"));
        assert!(patch.contains("msg.sender != owner"));

        let raw = deterministic_bank("patcher", "remediate", "accounting-pool", "");
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let patch = v["patchedSource"].as_str().unwrap();
        assert!(patch.contains("amount + bonus"));

        let raw = deterministic_bank("patcher", "remediate", "treasury-vault", "");
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let patch = v["patchedSource"].as_str().unwrap();
        // The one-line surgical fix: an owner check at the top of withdraw().
        assert!(patch.contains("function withdraw(address to, uint256 amount) external {\n        if (msg.sender != owner) revert NotOwner();"));
        assert!(patch.contains("contract TreasuryVault is IAuditTarget"));
    }

    #[test]
    fn audit_presets_serves_three_mode_a_targets() {
        let presets = audit_presets();
        let ids: Vec<&str> = presets.iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&"access-control-vault"));
        assert!(ids.contains(&"accounting-pool"));
        assert!(ids.contains(&"treasury-vault"));

        let treasury = presets.iter().find(|p| p.id == "treasury-vault").unwrap();
        assert_eq!(treasury.name, "TreasuryVault");
        assert_eq!(treasury.contract_name, "TreasuryVault");
        assert!(
            treasury
                .source
                .contains("contract TreasuryVault is IAuditTarget")
        );
        // The preset serves the buggy source: withdraw has no owner check.
        assert!(!treasury
            .source
            .contains("function withdraw(address to, uint256 amount) external {\n        if (msg.sender != owner)"));
        // The deterministic patch adds exactly that check.
        assert!(TREASURY_PATCH.contains("function withdraw(address to, uint256 amount) external {\n        if (msg.sender != owner) revert NotOwner();"));
        // The invariant test fails on the preset source and holds on the patch.
        assert!(TREASURY_INVARIANT_TEST.contains("test_invariant_onlyOwnerCanWithdraw"));
    }

    #[test]
    fn target_id_of_maps_known_contracts() {
        assert_eq!(target_id_of("AccessControlVault"), "access-control-vault");
        assert_eq!(target_id_of("AccountingPool"), "accounting-pool");
        assert_eq!(target_id_of("TreasuryVault"), "treasury-vault");
        assert_eq!(target_id_of("CustomThing"), "custom:CustomThing");
    }

    #[test]
    fn deterministic_developer_bank_html_is_well_formed() {
        let raw = deterministic_bank("developer", "develop", "", "");
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let html = v["artifact"].as_str().unwrap();
        let check = verifier::MissionVerification::new(1, 1, verifier::DeliverableKind::Html, html)
            .with_min_length(200);
        assert!(verifier::verify_mission(&check).unwrap().passed);
    }

    #[test]
    fn deterministic_researcher_bank_passes_checks() {
        let raw = deterministic_bank("researcher", "research", "", "");
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let report = v["report"].as_str().unwrap();
        let check =
            verifier::MissionVerification::new(1, 1, verifier::DeliverableKind::Report, report)
                .with_min_length(400)
                .with_must_contain(&["# "]);
        assert!(verifier::verify_mission(&check).unwrap().passed);
    }

    // --- planning and helpers ---

    #[test]
    fn planner_splits_budget_by_mode() {
        let budget = avax_to_wei("1").unwrap();
        let req = CreateMissionRequest {
            mode: MissionMode::Audit,
            title: None,
            prompt: "audit it".into(),
            budget_avax: "1".into(),
            target_id: Some("access-control-vault".into()),
            source: None,
            max_retries: None,
            deadline_minutes: None,
        };
        let plan = plan_mission(&req, budget, 1);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].kind, TaskKind::Audit);
        assert_eq!(plan[1].kind, TaskKind::Remediate);
        assert_eq!(plan[0].max_budget_wei + plan[1].max_budget_wei, budget);

        let req = CreateMissionRequest {
            mode: MissionMode::Mission,
            title: None,
            prompt: "build a page".into(),
            budget_avax: "1".into(),
            target_id: None,
            source: None,
            max_retries: None,
            deadline_minutes: None,
        };
        let plan = plan_mission(&req, budget, 1);
        assert_eq!(plan[0].kind, TaskKind::Research);
        assert_eq!(plan[1].kind, TaskKind::Develop);
    }

    #[test]
    fn infer_contract_name_works() {
        assert_eq!(
            infer_contract_name("contract AccessControlVault {"),
            "AccessControlVault"
        );
        assert_eq!(infer_contract_name("// nothing"), "Target");
    }

    #[test]
    fn extract_json_object_strips_fences() {
        let raw = "```json\n{\"a\": 1}\n```";
        assert_eq!(extract_json_object(raw).unwrap(), r#"{"a": 1}"#);
        let noisy = "prefix {\"b\": 2} suffix";
        assert_eq!(extract_json_object(noisy).unwrap(), r#"{"b": 2}"#);
    }

    #[test]
    fn iso_timestamp_formats_utc() {
        assert_eq!(iso_timestamp(0), "1970-01-01T00:00:00.000Z");
        // 2026-07-01T00:00:00Z (181 days into 2026, which is not a leap year).
        assert_eq!(iso_timestamp(1_782_864_000), "2026-07-01T00:00:00.000Z");
        assert_eq!(
            iso_timestamp(1_782_864_000 + 59),
            "2026-07-01T00:00:59.000Z"
        );
    }

    #[test]
    fn event_serialization_matches_contract_shape() {
        let ev = MissionEvent {
            seq: 7,
            mission_id: "m_01".into(),
            event_type: MercuryEventType::TaskSettled,
            timestamp: iso_timestamp(0),
            actor: "verifier".into(),
            message: "passed".into(),
            task_id: Some(3),
            chain: Some(ChainRef {
                tx_hash: "0xabc".into(),
                snowtrace_url: "https://testnet.snowtrace.io/tx/0xabc".into(),
                block_number: Some(123),
                simulated: false,
            }),
            data: serde_json::json!({"paidAvax": "0.1"}),
        };
        let json: serde_json::Value = serde_json::from_str(&ev.ws_frame()).unwrap();
        assert_eq!(json["event"], "mercury");
        assert_eq!(json["data"]["seq"], 7);
        assert_eq!(json["data"]["missionId"], "m_01");
        assert_eq!(json["data"]["type"], "task.settled");
        assert_eq!(json["data"]["taskId"], 3);
        assert_eq!(json["data"]["chain"]["txHash"], "0xabc");
        assert_eq!(json["data"]["data"]["paidAvax"], "0.1");
    }

    // --- end to end ---

    #[tokio::test]
    async fn end_to_end_mode_b_mission() {
        let (orch, sink) = sim_orchestrator();
        let req = CreateMissionRequest {
            mode: MissionMode::Mission,
            title: Some("Build a landing page".into()),
            prompt: "Research three competitors and build a landing page".into(),
            budget_avax: "1".into(),
            target_id: None,
            source: None,
            max_retries: Some(1),
            deadline_minutes: None,
        };
        let mission = orch.run(req).await.unwrap();
        let events = sink.events();

        assert_eq!(mission.tasks.len(), 2);
        assert!(
            mission
                .tasks
                .iter()
                .all(|t| t.status == TaskStatus::Completed)
        );
        assert_eq!(mission.phase, MissionPhase::Refunded);
        assert!(mission.result.is_some());

        // Event stream invariants.
        let seqs: Vec<u64> = events.iter().map(|e| e.seq).collect();
        let mut sorted = seqs.clone();
        sorted.sort_unstable();
        assert_eq!(seqs, sorted, "seq must be strictly increasing");
        assert!(seqs.windows(2).all(|w| w[0] < w[1]));
        let types: Vec<String> = events.iter().map(|e| e.event_type.to_string()).collect();
        let joined = types.join(",");
        assert!(joined.contains("proposal.submitted"));
        assert!(joined.contains("proposal.accepted"));
        assert!(joined.contains("task.settled"));
        assert!(joined.contains("budget.refunded"));
        assert!(joined.contains("mission.completed"));
        // Every onchain step carries a chain ref.
        for e in &events {
            if let Some(chain) = &e.chain {
                assert!(!chain.tx_hash.is_empty());
            }
        }
        // Paid <= budget.
        let spent = avax_to_wei(&mission.result.as_ref().unwrap().spent_avax).unwrap();
        let refunded = avax_to_wei(&mission.result.as_ref().unwrap().refunded_avax).unwrap();
        assert!(spent <= avax_to_wei("1").unwrap());
        assert_eq!(spent + refunded, avax_to_wei("1").unwrap());
    }

    #[tokio::test]
    async fn end_to_end_mode_a_audit() {
        // With the local EVM runner available this proves the known vault bug
        // end to end; without it the mission still completes deterministically
        // with failed tasks (verification reports forge availability).
        let (orch, sink) = sim_orchestrator();
        let req = CreateMissionRequest {
            mode: MissionMode::Audit,
            title: None,
            prompt: "Audit the benchmark vault and remediate it".into(),
            budget_avax: "1".into(),
            target_id: Some("access-control-vault".into()),
            source: None,
            max_retries: Some(1),
            deadline_minutes: None,
        };
        let mission = orch.run(req).await.unwrap();
        let events = sink.events();

        assert_eq!(mission.tasks.len(), 2);
        let joined: Vec<String> = events.iter().map(|e| e.event_type.to_string()).collect();
        let joined_s = joined.join(",");
        assert!(joined_s.contains("finding.reported"));
        assert!(joined_s.contains("remediation.proposed"));

        if forge_available() {
            assert!(
                mission
                    .tasks
                    .iter()
                    .all(|t| t.status == TaskStatus::Completed),
                "with forge present both audit tasks must pass"
            );
            assert_eq!(mission.phase, MissionPhase::Refunded);
        } else {
            // Deterministic degraded mode: tasks fail verification and the
            // budget is refunded, mission still completes with an error note.
            assert!(mission.result.is_some());
        }
    }

    #[tokio::test]
    async fn end_to_end_mission_rejects_invalid_request() {
        let (orch, _) = sim_orchestrator();
        let req = CreateMissionRequest {
            mode: MissionMode::Audit,
            title: None,
            prompt: "x".into(),
            budget_avax: "0".into(),
            target_id: Some("access-control-vault".into()),
            source: None,
            max_retries: None,
            deadline_minutes: None,
        };
        assert!(orch.run(req).await.is_err());
    }
}

#[test]
fn malformed_rpc_data_returns_errors() {
    assert!(hex_decode("0xaéb").is_err());
    assert!(decode_word("", usize::MAX).is_err());
    assert!(decode_string(&"ff".repeat(32), 0).is_err());
    assert!(decode_string(&format!("{:064x}{}", 32, "ff".repeat(32)), 0).is_err());
}
