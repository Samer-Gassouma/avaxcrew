//! MERCURY deterministic verification engine.
//!
//! Two verification modes, both fully deterministic (same inputs always yield
//! the same report, hashes and pass/fail decision):
//!
//! * **Mode A — smart-contract invariant verification & auto-remediation.**
//!   The verifier writes the target Solidity source plus the invariant test
//!   into a fresh temporary project, runs the local EVM test runner
//!   (`forge test --json`) and parses the per-test results. A finding is
//!   considered *proven* only when the invariant test fails against the
//!   original contract. A remediation patch is accepted only when the same
//!   invariant test (plus any functional tests) passes against the patched
//!   contract. No network access is required.
//!
//! * **Mode B — general autonomous mission.** Deliverables (JSON, HTML, code
//!   or markdown reports) are validated by deterministic structural checks
//!   and stamped with a keccak256 evidence hash over the UTF-8 content, so
//!   the on-chain `evidenceHash`/`verificationHash` can be reproduced from
//!   the raw deliverable alone.
//!
//! Required dependencies (Cargo.toml):
//!
//! ```toml
//! [dependencies]
//! serde = { version = "1", features = ["derive"] }
//! serde_json = "1"
//! sha3 = "0.10"
//! ```

use serde::Serialize;
use sha3::{Digest, Keccak256};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Default Solidity version pinned for every temporary verification project.
pub const DEFAULT_SOLC_VERSION: &str = "0.8.24";

/// Forge-std fallback shim only when the real library cannot be located.
const SHIM_FORGE_STD: &[(&str, &str)] = &[
    (
        "src/Vm.sol",
        r#"// SPDX-License-Identifier: MIT
pragma solidity >=0.8.0 <0.9.0;

interface Vm {
    function prank(address) external;
    function startPrank(address) external;
    function stopPrank() external;
    function deal(address, uint256) external;
    function expectRevert() external;
    function expectRevert(bytes calldata) external;
    function warp(uint256) external;
    function roll(uint256) external;
    function fee(uint256) external;
    function chainId(uint256) external;
    function label(address, string calldata) external;
    function addr(uint256) external view returns (address);
    function sign(uint256, bytes32) external returns (uint8, bytes32, bytes32);
    function assume(bool) external;
    function skip(bool) external;
    function etch(address, bytes calldata) external;
    function mockCall(address, bytes calldata, bytes calldata) external;
    function getCode(string calldata) external view returns (bytes memory);
    function envUint(string calldata) external view returns (uint256);
    function envAddress(string calldata) external view returns (address);
    function envString(string calldata) external view returns (string memory);
    function envBytes32(string calldata) external view returns (bytes32);
    function envBool(string calldata) external view returns (bool);
}
"#,
    ),
    (
        "src/console.sol",
        r#"// SPDX-License-Identifier: MIT
pragma solidity >=0.8.0 <0.9.0;

library console {
    function log(string memory) internal pure {}
    function logUint(uint256) internal pure {}
    function logInt(int256) internal pure {}
    function logAddress(address) internal pure {}
    function logBool(bool) internal pure {}
    function logBytes(bytes memory) internal pure {}
    function logBytes32(bytes32) internal pure {}
    function logString(string memory) internal pure {}
}
"#,
    ),
    (
        "src/StdCheats.sol",
        r#"// SPDX-License-Identifier: MIT
pragma solidity >=0.8.0 <0.9.0;

import {Vm} from "./Vm.sol";

abstract contract StdCheatsSafe {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));
}

abstract contract StdCheats is StdCheatsSafe {}
"#,
    ),
    (
        "src/Test.sol",
        r#"// SPDX-License-Identifier: MIT
pragma solidity >=0.8.0 <0.9.0;

import {Vm} from "./Vm.sol";
import {StdCheatsSafe} from "./StdCheats.sol";

abstract contract CommonBase is StdCheatsSafe {
    address internal constant VM_ADDRESS =
        address(uint160(uint256(keccak256("hevm cheat code"))));
    Vm internal constant vm = Vm(VM_ADDRESS);
}

abstract contract TestBase is CommonBase {
    function assertTrue(bool cond) internal pure {
        require(cond, "assertion failed");
    }
    function assertTrue(bool cond, string memory err) internal pure {
        require(cond, err);
    }
    function assertFalse(bool cond) internal pure {
        require(!cond, "assertion failed");
    }
    function assertEq(uint256 a, uint256 b) internal pure { require(a == b, "assertEq: uint256"); }
    function assertEq(uint256 a, uint256 b, string memory err) internal pure { require(a == b, err); }
    function assertEq(int256 a, int256 b) internal pure { require(a == b, "assertEq: int256"); }
    function assertEq(address a, address b) internal pure { require(a == b, "assertEq: address"); }
    function assertEq(address a, address b, string memory err) internal pure { require(a == b, err); }
    function assertEq(bool a, bool b) internal pure { require(a == b, "assertEq: bool"); }
    function assertEq(bytes32 a, bytes32 b) internal pure { require(a == b, "assertEq: bytes32"); }
    function assertEq(string memory a, string memory b) internal pure {
        require(keccak256(bytes(a)) == keccak256(bytes(b)), "assertEq: string");
    }
    function assertEq(bytes memory a, bytes memory b) internal pure {
        require(keccak256(a) == keccak256(b), "assertEq: bytes");
    }
    function assertNotEq(uint256 a, uint256 b) internal pure { require(a != b, "assertNotEq: uint256"); }
    function assertNotEq(address a, address b) internal pure { require(a != b, "assertNotEq: address"); }
    function assertGt(uint256 a, uint256 b) internal pure { require(a > b, "assertGt"); }
    function assertGt(int256 a, int256 b) internal pure { require(a > b, "assertGt: int256"); }
    function assertGe(uint256 a, uint256 b) internal pure { require(a >= b, "assertGe"); }
    function assertLt(uint256 a, uint256 b) internal pure { require(a < b, "assertLt"); }
    function assertLe(uint256 a, uint256 b) internal pure { require(a <= b, "assertLe"); }
}

abstract contract Test is TestBase {}
"#,
    ),
];

/// Outcome of one test function as parsed from the machine-readable test output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestOutcome {
    /// Fully qualified test name, e.g. `test_invariantOnlyOwner()(bool)` or `InvariantTest.test_invariant()`.
    pub name: String,
    pub status: TestStatus,
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestStatus {
    Pass,
    Fail,
    Skipped,
}

impl fmt::Display for TestStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TestStatus::Pass => write!(f, "pass"),
            TestStatus::Fail => write!(f, "fail"),
            TestStatus::Skipped => write!(f, "skipped"),
        }
    }
}

/// One named, deterministic check inside a [`VerificationReport`].
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

impl CheckResult {
    pub fn ok(name: &str, detail: String) -> Self {
        Self {
            name: name.to_string(),
            passed: true,
            detail,
        }
    }

    pub fn fail(name: &str, detail: String) -> Self {
        Self {
            name: name.to_string(),
            passed: false,
            detail,
        }
    }
}

/// How a verification was performed.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VerificationKind {
    /// Deterministic local EVM test run (`forge test --json`).
    Forge,
    /// Deterministic structural checks (Mode B deliverables).
    Checks,
}

/// Deliverable kind for Mode B structural validation.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DeliverableKind {
    /// A JSON document (research data, task output).
    Json,
    /// A standalone HTML page.
    Html,
    /// Source code (Solidity, JavaScript, TypeScript, Rust, ...).
    Code,
    /// A markdown report.
    Report,
}

/// The verification result consumed by the orchestrator and the API.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VerificationReport {
    pub task_id: u32,
    pub passed: bool,
    pub kind: VerificationKind,
    /// Exact command line that was executed (Mode A) or `"structural-checks"`.
    pub command: String,
    pub exit_code: Option<i32>,
    /// Raw stdout of the test run (Mode A) or a summary of the checks (Mode B).
    pub output: String,
    pub checks: Vec<CheckResult>,
    /// keccak256 over the canonical verification record (0x-prefixed).
    pub verification_hash: String,
    pub notes: String,
    pub attempt: u8,
}

impl VerificationReport {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

#[derive(Debug)]
pub enum VerifierError {
    ForgeNotFound {
        searched: Vec<String>,
    },
    ForgeMissingInProject {
        dir: PathBuf,
    },
    Io(std::io::Error),
    Json(serde_json::Error),
    NoTestsInOutput,
    UnparseableForgeOutput {
        exit_code: Option<i32>,
        stderr: String,
    },
    Timeout {
        command: String,
        seconds: u64,
    },
}

impl fmt::Display for VerifierError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VerifierError::ForgeNotFound { searched } => {
                write!(
                    f,
                    "forge binary not found; searched: {}",
                    searched.join(", ")
                )
            }
            VerifierError::ForgeMissingInProject { dir } => {
                write!(f, "forge vanished while verifying in {}", dir.display())
            }
            VerifierError::Io(e) => write!(f, "io error: {e}"),
            VerifierError::Json(e) => write!(f, "json error: {e}"),
            VerifierError::NoTestsInOutput => {
                write!(f, "no test results found in forge output")
            }
            VerifierError::UnparseableForgeOutput { exit_code, stderr } => {
                write!(
                    f,
                    "forge produced no parseable test output (exit {:?}): {}",
                    exit_code, stderr
                )
            }
            VerifierError::Timeout { command, seconds } => {
                write!(f, "{command} timed out after {seconds}s")
            }
        }
    }
}

impl std::error::Error for VerifierError {}

impl From<std::io::Error> for VerifierError {
    fn from(e: std::io::Error) -> Self {
        VerifierError::Io(e)
    }
}

impl From<serde_json::Error> for VerifierError {
    fn from(e: serde_json::Error) -> Self {
        VerifierError::Json(e)
    }
}

// ---------------------------------------------------------------------------
// Hashing
// ---------------------------------------------------------------------------

/// keccak256 (Ethereum flavour) of `data`, 0x-prefixed lowercase hex.
/// Matches `cast keccak` for UTF-8 content.
pub fn keccak256_hex(data: &[u8]) -> String {
    let digest = Keccak256::digest(data);
    let mut out = String::with_capacity(66);
    out.push_str("0x");
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// keccak256 of UTF-8 text — the canonical content hash used on chain.
pub fn content_hash(text: &str) -> String {
    keccak256_hex(text.as_bytes())
}

// ---------------------------------------------------------------------------
// forge discovery and execution
// ---------------------------------------------------------------------------

/// System-wide install locations checked after `FORGE_PATH` / `MERCURY_FORGE_BIN`
/// and `~/.foundry/bin/forge`. Containers install Foundry here, and `PATH` is
/// not always inherited by the server process.
const SYSTEM_FORGE_PATHS: &[&str] = &["/usr/local/bin/forge"];

/// Resolve the forge binary: explicit path, `MERCURY_FORGE_BIN`,
/// `~/.foundry/bin/forge`, `/usr/local/bin/forge`, then `forge` on `PATH`.
pub fn locate_forge(explicit: Option<&Path>) -> Result<PathBuf, VerifierError> {
    let env_bin = std::env::var("MERCURY_FORGE_BIN").ok();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let path_env = std::env::var_os("PATH");
    let system_paths = SYSTEM_FORGE_PATHS.iter().map(Path::new).collect::<Vec<_>>();
    locate_forge_in(
        explicit,
        env_bin.as_deref(),
        home.as_deref(),
        path_env.as_deref(),
        &system_paths,
    )
}

fn locate_forge_in(
    explicit: Option<&Path>,
    env_bin: Option<&str>,
    home: Option<&Path>,
    path_env: Option<&std::ffi::OsStr>,
    system_paths: &[&Path],
) -> Result<PathBuf, VerifierError> {
    let mut searched: Vec<String> = Vec::new();
    let check = |p: &Path, searched: &mut Vec<String>| -> Option<PathBuf> {
        searched.push(p.display().to_string());
        p.is_file().then(|| p.to_path_buf())
    };
    if let Some(p) = explicit.filter(|p| !p.as_os_str().is_empty()) {
        return check(p, &mut searched).ok_or(VerifierError::ForgeNotFound { searched });
    }
    if let Some(p) = env_bin
        .filter(|v| !v.is_empty())
        .and_then(|v| check(Path::new(v), &mut searched))
    {
        return Ok(p);
    }
    if let Some(p) = home
        .map(|h| h.join(".foundry/bin/forge"))
        .and_then(|p| check(&p, &mut searched))
    {
        return Ok(p);
    }
    for system in system_paths {
        if let Some(p) = check(system, &mut searched) {
            return Ok(p);
        }
    }
    if let Some(paths) = path_env {
        for dir in std::env::split_paths(paths) {
            let p = dir.join("forge");
            if let Some(p) = check(&p, &mut searched) {
                return Ok(p);
            }
        }
    }
    Err(VerifierError::ForgeNotFound { searched })
}

/// True when a usable forge binary can be resolved.
pub fn forge_available() -> bool {
    locate_forge(None).is_ok()
}

/// True when a usable forge binary can be resolved using an optional
/// configured override (`FORGE_PATH`).
pub fn forge_available_with(explicit: Option<&Path>) -> bool {
    locate_forge(explicit).is_ok()
}

/// Run `forge test --json` inside `project_dir`, bounded by `timeout`.
///
/// Returns `(exit_code, stdout, stderr)`. A non-zero exit code is *not* an
/// error here: a deliberately failing invariant is the expected outcome on
/// the original contract. Callers inspect the parsed test results.
pub fn run_forge_test(
    forge: &Path,
    project_dir: &Path,
    timeout: Duration,
) -> Result<(Option<i32>, String, String), VerifierError> {
    if !forge.is_file() {
        return Err(VerifierError::ForgeMissingInProject {
            dir: project_dir.to_path_buf(),
        });
    }
    let mut cmd = Command::new(forge);
    cmd.arg("test").arg("--json");
    // Allow pointing at a pre-installed compiler when automatic downloads are
    // unavailable: MERCURY_SOLC_PATH=<binary> becomes `--use <binary>`.
    if let Ok(solc_path) = std::env::var("MERCURY_SOLC_PATH") {
        let p = PathBuf::from(solc_path);
        if p.is_file() {
            cmd.arg("--use").arg(&p);
        }
    }
    let mut child = cmd
        .current_dir(project_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let start = Instant::now();
    loop {
        match child.try_wait()? {
            Some(status) => {
                let output = child.wait_with_output()?;
                return Ok((
                    status.code(),
                    String::from_utf8_lossy(&output.stdout).into_owned(),
                    String::from_utf8_lossy(&output.stderr).into_owned(),
                ));
            }
            None => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(VerifierError::Timeout {
                        command: format!("{} test --json", forge.display()),
                        seconds: timeout.as_secs(),
                    });
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Parse `forge test --json` output. Tolerates the format variants across
/// releases: flat map `name -> result`, nested `suite -> name -> result`,
/// status vocabulary `pass/fail/skipped` and `success/failure/skipped`, plus
/// the legacy `success: bool` fallback field.
pub fn parse_forge_json(raw: &str) -> Result<Vec<TestOutcome>, VerifierError> {
    let value: serde_json::Value = serde_json::from_str(raw)?;
    let mut outcomes = Vec::new();
    collect_test_outcomes(&value, &mut outcomes, 0);
    if outcomes.is_empty() {
        return Err(VerifierError::NoTestsInOutput);
    }
    outcomes.sort_by(|a, b| a.name.cmp(&b.name));
    // Suite wrappers can expose the same tests twice (directly and under
    // `test_results`); keep the first occurrence of each name.
    outcomes.dedup_by(|a, b| a.name == b.name);
    Ok(outcomes)
}

fn collect_test_outcomes(value: &serde_json::Value, out: &mut Vec<TestOutcome>, depth: usize) {
    let serde_json::Value::Object(map) = value else {
        return;
    };
    for (name, entry) in map {
        if looks_like_test_result(entry) {
            out.push(TestOutcome {
                name: name.clone(),
                status: status_of(entry),
                reason: entry
                    .get("reason")
                    .and_then(|r| r.as_str())
                    .map(|s| s.to_string()),
            });
        } else if depth < 2 && entry.is_object() {
            // Suite wrapper keyed by `path:contract` -> map of test signatures.
            collect_test_outcomes(entry, out, depth + 1);
        }
    }
}

fn looks_like_test_result(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => {
            map.contains_key("status") || map.contains_key("success") || map.contains_key("kind")
        }
        _ => false,
    }
}

fn status_of(entry: &serde_json::Value) -> TestStatus {
    if let Some(status) = entry.get("status").and_then(|s| s.as_str()) {
        match status.to_ascii_lowercase().as_str() {
            "pass" | "success" | "ok" => return TestStatus::Pass,
            "fail" | "failure" | "failed" => return TestStatus::Fail,
            "skipped" | "skip" => return TestStatus::Skipped,
            _ => {}
        }
    }
    if let Some(success) = entry.get("success").and_then(|s| s.as_bool()) {
        return if success {
            TestStatus::Pass
        } else {
            TestStatus::Fail
        };
    }
    TestStatus::Fail
}

// ---------------------------------------------------------------------------
// Temporary Foundry project
// ---------------------------------------------------------------------------

/// Input for Mode A verification.
#[derive(Clone, Debug)]
pub struct AuditVerification {
    pub task_id: u32,
    pub attempt: u8,
    pub contract_name: String,
    /// The contract under audit, unmodified.
    pub original_source: String,
    /// Full `.t.sol` content of the invariant test written against the contract.
    pub invariant_test: String,
    /// Optional additional functional test file; must keep passing on the patched contract.
    pub functional_test: Option<String>,
    /// The proposed remediation. When `None` only the finding is proven
    /// (invariant must fail on the original).
    pub patched_source: Option<String>,
    /// Explicit forge path; resolved from the environment when `None`.
    pub forge_bin: Option<PathBuf>,
    /// Timeout for each forge run.
    pub timeout: Duration,
}

impl AuditVerification {
    pub fn new(
        task_id: u32,
        attempt: u8,
        contract_name: &str,
        original_source: &str,
        invariant_test: &str,
    ) -> Self {
        Self {
            task_id,
            attempt,
            contract_name: contract_name.to_string(),
            original_source: original_source.to_string(),
            invariant_test: invariant_test.to_string(),
            functional_test: None,
            patched_source: None,
            forge_bin: None,
            timeout: Duration::from_secs(
                std::env::var("MERCURY_FORGE_TIMEOUT_SECS")
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(180),
            ),
        }
    }

    pub fn with_patch(mut self, patched_source: &str) -> Self {
        self.patched_source = Some(patched_source.to_string());
        self
    }

    pub fn with_functional_test(mut self, functional_test: &str) -> Self {
        self.functional_test = Some(functional_test.to_string());
        self
    }

    pub fn with_forge(mut self, forge_bin: PathBuf) -> Self {
        self.forge_bin = Some(forge_bin);
        self
    }
}

/// Deterministic per-run project directory: same task/attempt always maps to
/// the same path, so repeated verification overwrites stale artifacts.
pub fn project_dir(task_id: u32, attempt: u8) -> PathBuf {
    std::env::temp_dir().join(format!("mercury-verify-{task_id}-{attempt}"))
}

fn keep_temp() -> bool {
    std::env::var("MERCURY_KEEP_TEMP")
        .map(|v| v == "1")
        .unwrap_or(false)
}

/// Write a minimal Foundry project into `dir`: `foundry.toml`, the target
/// source in `src/`, the invariant test and optional functional test in
/// `test/`, plus a local forge-std when the tests import one.
fn write_project(
    dir: &Path,
    contract_name: &str,
    source: &str,
    invariant_test: &str,
    functional_test: Option<&str>,
) -> Result<(), VerifierError> {
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    fs::create_dir_all(dir.join("src"))?;
    fs::create_dir_all(dir.join("test"))?;

    fs::write(
        dir.join("foundry.toml"),
        format!(
            "[profile.default]\nsrc = \"src\"\nout = \"out\"\nlibs = [\"lib\"]\ntest = \"test\"\nsolc_version = \"{DEFAULT_SOLC_VERSION}\"\n"
        ),
    )?;
    fs::write(dir.join("src").join(format!("{contract_name}.sol")), source)?;
    fs::write(dir.join("test").join("InvariantTest.t.sol"), invariant_test)?;
    if let Some(ft) = functional_test {
        fs::write(dir.join("test").join("FunctionalTest.t.sol"), ft)?;
    }
    if needs_forge_std(invariant_test) || functional_test.map(needs_forge_std).unwrap_or(false) {
        provision_forge_std(dir)?;
    }
    Ok(())
}

fn needs_forge_std(test_source: &str) -> bool {
    test_source.contains("forge-std/")
}

/// Provide a usable forge-std under `lib/forge-std`:
/// 1. `MERCURY_FORGE_STD_DIR` (a checkout of forge-std),
/// 2. `contracts/lib/forge-std` walking up from the current directory,
/// 3. `~/.foundry/lib/forge-std`,
/// 4. a minimal self-contained shim implementing `Test`, `Vm` and `console`.
fn provision_forge_std(dir: &Path) -> Result<(), VerifierError> {
    let candidates: Vec<PathBuf> = {
        let mut v = Vec::new();
        if let Ok(env_dir) = std::env::var("MERCURY_FORGE_STD_DIR") {
            v.push(PathBuf::from(env_dir));
        }
        if let Ok(cwd) = std::env::current_dir() {
            for ancestor in cwd.ancestors() {
                v.push(ancestor.join("contracts/lib/forge-std"));
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            v.push(Path::new(&home).join(".foundry/lib/forge-std"));
        }
        v
    };
    for candidate in candidates {
        if candidate.join("src/Test.sol").is_file() {
            let dest = dir.join("lib/forge-std");
            copy_dir(&candidate, &dest)?;
            return Ok(());
        }
    }
    for (rel, content) in SHIM_FORGE_STD {
        let target = dir.join("lib/forge-std").join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, content)?;
    }
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), VerifierError> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Mode A: invariant verification & auto-remediation
// ---------------------------------------------------------------------------

/// Run Mode A verification.
///
/// * With `patched_source: None`: prove the finding — the invariant test must
///   fail against the original contract.
/// * With `patched_source: Some(patch)`: prove the remediation — the invariant
///   must still fail on the original and every test (invariant + functional)
///   must pass on the patched contract.
pub fn verify_audit(a: &AuditVerification) -> Result<VerificationReport, VerifierError> {
    let forge = locate_forge(a.forge_bin.as_deref())?;
    let dir = project_dir(a.task_id, a.attempt);

    let mut checks: Vec<CheckResult> = Vec::new();
    let mut output_parts: Vec<String> = Vec::new();

    // --- Stage 1: original contract, invariant must fail. -----------------
    write_project(
        &dir,
        &a.contract_name,
        &a.original_source,
        &a.invariant_test,
        a.functional_test.as_deref(),
    )?;
    let (code, stdout, stderr) = run_forge_test(&forge, &dir, a.timeout)?;
    let mut exit_code = code;
    output_parts.push(stdout.clone());

    let stage1 = match parse_forge_json(&stdout) {
        Ok(outcomes) => {
            checks.push(CheckResult::ok(
                "compile_original",
                format!("compiled and ran {} test(s)", outcomes.len()),
            ));
            outcomes
        }
        Err(_) => {
            checks.push(CheckResult::fail(
                "compile_original",
                format!(
                    "build failed or no tests ran; stderr: {}",
                    truncate(&stderr, 500)
                ),
            ));
            Vec::new()
        }
    };

    if !stage1.is_empty() {
        let (invariant, functional) = split_tests(&stage1);
        let failing_invariant: Vec<&TestOutcome> = invariant
            .iter()
            .copied()
            .filter(|t| t.status == TestStatus::Fail)
            .collect();
        if failing_invariant.is_empty() {
            let detail = if invariant.is_empty() {
                "no invariant test found (expected test names containing \"invariant\")".to_string()
            } else {
                format!(
                    "invariant test(s) unexpectedly pass on the original contract: {}",
                    names(&invariant)
                )
            };
            checks.push(CheckResult::fail("invariant_fails_on_original", detail));
        } else {
            let mut detail = String::from("proven on the EVM: ");
            for t in &failing_invariant {
                let reason = t.reason.as_deref().unwrap_or("reverted");
                detail.push_str(&format!("{} ({}) ", t.name, reason));
            }
            checks.push(CheckResult::ok("invariant_fails_on_original", detail));
        }
        for t in &functional {
            if t.status == TestStatus::Fail {
                checks.push(CheckResult::fail(
                    "functional_tests_pass_on_original",
                    format!(
                        "functional test failed on the original contract: {}",
                        t.name
                    ),
                ));
            }
        }
        if functional.is_empty() && !invariant.is_empty() {
            // No dedicated functional tests: nothing extra to require here.
        }
    }

    // --- Stage 2: patched contract, everything must pass. -----------------
    let mut stage2_summary = String::from("no patched source provided; finding proof only");
    if let Some(patched) = &a.patched_source {
        write_project(
            &dir,
            &a.contract_name,
            patched,
            &a.invariant_test,
            a.functional_test.as_deref(),
        )?;
        let (code2, stdout2, stderr2) = run_forge_test(&forge, &dir, a.timeout)?;
        exit_code = code2;
        output_parts.push(stdout2.clone());

        match parse_forge_json(&stdout2) {
            Ok(outcomes) => {
                checks.push(CheckResult::ok(
                    "compile_patched",
                    format!("compiled and ran {} test(s)", outcomes.len()),
                ));
                let (invariant, functional) = split_tests(&outcomes);
                let failing_invariant: Vec<&TestOutcome> = invariant
                    .iter()
                    .copied()
                    .filter(|t| t.status != TestStatus::Pass)
                    .collect();
                let failing_functional: Vec<&TestOutcome> = functional
                    .iter()
                    .copied()
                    .filter(|t| t.status != TestStatus::Pass)
                    .collect();
                let skipped: Vec<&TestOutcome> = outcomes
                    .iter()
                    .filter(|t| t.status == TestStatus::Skipped)
                    .collect();

                if failing_invariant.is_empty() && !invariant.is_empty() {
                    checks.push(CheckResult::ok(
                        "invariant_holds_on_patched",
                        format!(
                            "all {} invariant test(s) pass on the patched contract",
                            invariant.len()
                        ),
                    ));
                } else {
                    checks.push(CheckResult::fail(
                        "invariant_holds_on_patched",
                        format!(
                            "invariant still failing on patched contract: {}",
                            names(&failing_invariant)
                        ),
                    ));
                }
                if failing_functional.is_empty() {
                    checks.push(CheckResult::ok(
                        "functional_tests_pass_on_patched",
                        if functional.is_empty() {
                            "no functional tests provided".to_string()
                        } else {
                            format!(
                                "all {} functional test(s) pass on the patched contract",
                                functional.len()
                            )
                        },
                    ));
                } else {
                    checks.push(CheckResult::fail(
                        "functional_tests_pass_on_patched",
                        format!("functional regression: {}", names(&failing_functional)),
                    ));
                }
                if skipped.is_empty() {
                    checks.push(CheckResult::ok(
                        "no_skipped_tests",
                        "every test executed".to_string(),
                    ));
                } else {
                    checks.push(CheckResult::fail(
                        "no_skipped_tests",
                        format!("skipped test(s): {}", names(&skipped)),
                    ));
                }
                stage2_summary = format!(
                    "patched run: {} pass, {} fail, {} skipped",
                    outcomes
                        .iter()
                        .filter(|t| t.status == TestStatus::Pass)
                        .count(),
                    outcomes
                        .iter()
                        .filter(|t| t.status == TestStatus::Fail)
                        .count(),
                    skipped.len()
                );
            }
            Err(_) => {
                checks.push(CheckResult::fail(
                    "compile_patched",
                    format!(
                        "patched contract failed to build; stderr: {}",
                        truncate(&stderr2, 500)
                    ),
                ));
                stage2_summary = "patched contract failed to build".to_string();
            }
        }
    }

    let passed = !checks.is_empty() && checks.iter().all(|c| c.passed);
    let verification_hash = verification_hash_of(a, &checks, &stage1, stage2_summary.as_str());
    let notes = format!(
        "mode A; original: invariant {}; {}",
        if checks
            .iter()
            .any(|c| c.name == "invariant_fails_on_original" && c.passed)
        {
            "fails (finding proven)"
        } else {
            "not proven"
        },
        stage2_summary
    );

    if !keep_temp() && dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }

    Ok(VerificationReport {
        task_id: a.task_id,
        passed,
        kind: VerificationKind::Forge,
        command: format!("{} test --json", forge.display()),
        exit_code,
        output: output_parts.join("\n\n--- stage separator ---\n\n"),
        checks,
        verification_hash,
        notes,
        attempt: a.attempt,
    })
}

/// Split parsed tests into invariant and functional sets. Tests whose name
/// contains "invariant" are invariant tests; when no such tests exist, every
/// test is treated as an invariant test (so the finding can still be proven).
fn split_tests(outcomes: &[TestOutcome]) -> (Vec<&TestOutcome>, Vec<&TestOutcome>) {
    let mut invariant = Vec::new();
    let mut functional = Vec::new();
    for t in outcomes {
        if t.name.to_ascii_lowercase().contains("invariant") {
            invariant.push(t);
        } else {
            functional.push(t);
        }
    }
    if invariant.is_empty() {
        invariant = outcomes.iter().collect();
        functional.clear();
    }
    (invariant, functional)
}

fn names(tests: &[&TestOutcome]) -> String {
    let names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
    if names.is_empty() {
        "-".to_string()
    } else {
        names.join(", ")
    }
}

/// Canonical, order-independent hash over the whole verification record.
fn verification_hash_of(
    a: &AuditVerification,
    checks: &[CheckResult],
    stage1: &[TestOutcome],
    stage2_summary: &str,
) -> String {
    let mut canonical = String::new();
    canonical.push_str("mercury|mode-a|v1\n");
    canonical.push_str(&format!("task|{}\n", a.task_id));
    canonical.push_str(&format!("attempt|{}\n", a.attempt));
    canonical.push_str(&format!("contract|{}\n", a.contract_name));
    canonical.push_str(&format!("source|{}\n", content_hash(&a.original_source)));
    canonical.push_str(&format!("test|{}\n", content_hash(&a.invariant_test)));
    canonical.push_str(&format!(
        "functional|{}\n",
        a.functional_test
            .as_deref()
            .map(content_hash)
            .unwrap_or_else(|| "-".to_string())
    ));
    canonical.push_str(&format!(
        "patched|{}\n",
        a.patched_source
            .as_deref()
            .map(content_hash)
            .unwrap_or_else(|| "-".to_string())
    ));
    canonical.push_str("stage1\n");
    for t in stage1 {
        canonical.push_str(&format!("{}|{}\n", t.name, t.status));
    }
    canonical.push_str("stage2\n");
    canonical.push_str(stage2_summary);
    canonical.push('\n');
    canonical.push_str("checks\n");
    for c in checks {
        canonical.push_str(&format!("{}|{}|{}\n", c.name, c.passed, c.detail));
    }
    content_hash(&canonical)
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}...", &s[..s.floor_char_boundary(max)])
    }
}

// ---------------------------------------------------------------------------
// Mode B: deterministic deliverable validation
// ---------------------------------------------------------------------------

/// Input for Mode B verification.
#[derive(Clone, Debug)]
pub struct MissionVerification {
    pub task_id: u32,
    pub attempt: u8,
    pub kind: DeliverableKind,
    /// The raw deliverable content.
    pub content: String,
    /// Optional language hint for `Code` deliverables.
    pub language: Option<String>,
    /// JSON only: top-level keys that must be present and non-null.
    pub required_keys: Vec<String>,
    /// Substrings that must appear in the content.
    pub must_contain: Vec<String>,
    /// Minimum content length in bytes.
    pub min_length: usize,
}

impl MissionVerification {
    pub fn new(task_id: u32, attempt: u8, kind: DeliverableKind, content: &str) -> Self {
        Self {
            task_id,
            attempt,
            kind,
            content: content.to_string(),
            language: None,
            required_keys: Vec::new(),
            must_contain: Vec::new(),
            min_length: 0,
        }
    }

    pub fn with_language(mut self, language: &str) -> Self {
        self.language = Some(language.to_string());
        self
    }

    pub fn with_required_keys(mut self, keys: &[&str]) -> Self {
        self.required_keys = keys.iter().map(|k| k.to_string()).collect();
        self
    }

    pub fn with_must_contain(mut self, needles: &[&str]) -> Self {
        self.must_contain = needles.iter().map(|n| n.to_string()).collect();
        self
    }

    pub fn with_min_length(mut self, min: usize) -> Self {
        self.min_length = min;
        self
    }
}

/// Run Mode B verification: deterministic structural checks plus the
/// keccak256 evidence hash of the deliverable content.
pub fn verify_mission(v: &MissionVerification) -> Result<VerificationReport, VerifierError> {
    let evidence_hash = content_hash(&v.content);
    let mut checks: Vec<CheckResult> = Vec::new();
    let mut output_lines: Vec<String> = Vec::new();

    output_lines.push(format!("kind: {:?}", v.kind));
    output_lines.push(format!(
        "evidence hash (keccak256 of content): {evidence_hash}"
    ));
    output_lines.push(format!("content length: {} bytes", v.content.len()));

    // Common checks.
    if v.content.len() >= v.min_length {
        checks.push(CheckResult::ok(
            "min_length",
            format!(
                "content is {} bytes (min {})",
                v.content.len(),
                v.min_length
            ),
        ));
    } else {
        checks.push(CheckResult::fail(
            "min_length",
            format!(
                "content is {} bytes, min required {}",
                v.content.len(),
                v.min_length
            ),
        ));
    }
    for (i, needle) in v.must_contain.iter().enumerate() {
        if v.content.contains(needle.as_str()) {
            checks.push(CheckResult::ok(
                &format!("must_contain_{i}"),
                format!("contains required text ({})", truncate(needle, 60)),
            ));
        } else {
            checks.push(CheckResult::fail(
                &format!("must_contain_{i}"),
                format!("missing required text ({})", truncate(needle, 60)),
            ));
        }
    }

    // Kind-specific checks.
    match v.kind {
        DeliverableKind::Json => {
            check_json(&v.content, &v.required_keys, &mut checks, &mut output_lines)
        }
        DeliverableKind::Html => check_html(&v.content, &mut checks, &mut output_lines),
        DeliverableKind::Code => check_code(
            &v.content,
            v.language.as_deref(),
            &mut checks,
            &mut output_lines,
        ),
        DeliverableKind::Report => check_report(&v.content, &mut checks, &mut output_lines),
    }

    let passed = checks.iter().all(|c| c.passed);
    let verification_hash = mission_verification_hash(v, &checks, &evidence_hash);
    let notes = format!(
        "mode B; {} of {} checks passed; evidence {}",
        checks.iter().filter(|c| c.passed).count(),
        checks.len(),
        evidence_hash
    );

    Ok(VerificationReport {
        task_id: v.task_id,
        passed,
        kind: VerificationKind::Checks,
        command: "structural-checks".to_string(),
        exit_code: if passed { Some(0) } else { Some(1) },
        output: output_lines.join("\n"),
        checks,
        verification_hash,
        notes,
        attempt: v.attempt,
    })
}

fn check_json(
    content: &str,
    required_keys: &[String],
    checks: &mut Vec<CheckResult>,
    output: &mut Vec<String>,
) {
    match serde_json::from_str::<serde_json::Value>(content) {
        Ok(serde_json::Value::Object(map)) => {
            checks.push(CheckResult::ok(
                "parses_as_json_object",
                format!("valid JSON object with {} top-level keys", map.len()),
            ));
            for key in required_keys {
                match map.get(key) {
                    Some(serde_json::Value::Null) | None => checks.push(CheckResult::fail(
                        &format!("json_key_{key}"),
                        format!("required key \"{key}\" missing or null"),
                    )),
                    Some(value) => {
                        checks.push(CheckResult::ok(
                            &format!("json_key_{key}"),
                            format!(
                                "required key \"{key}\" present ({})",
                                truncate(&value.to_string(), 60)
                            ),
                        ));
                        output.push(format!("{key}: {}", truncate(&value.to_string(), 200)));
                    }
                }
            }
        }
        Ok(other) => checks.push(CheckResult::fail(
            "parses_as_json_object",
            format!(
                "valid JSON but not an object ({}), expected a top-level object",
                type_name(&other)
            ),
        )),
        Err(e) => checks.push(CheckResult::fail(
            "parses_as_json_object",
            format!("invalid JSON: {e}"),
        )),
    }
}

fn check_html(content: &str, checks: &mut Vec<CheckResult>, output: &mut Vec<String>) {
    let lower = content.to_ascii_lowercase();
    let has_doc = lower.contains("<!doctype html");
    let has_html = lower.contains("<html");
    if has_doc || has_html {
        checks.push(CheckResult::ok(
            "html_document_structure",
            "document opens with a doctype or <html>".to_string(),
        ));
    } else {
        checks.push(CheckResult::fail(
            "html_document_structure",
            "missing <!doctype html> or <html>".to_string(),
        ));
    }
    for (tag, label) in [("title", "title"), ("body", "body"), ("head", "head")] {
        if lower.contains(&format!("<{tag}")) && lower.contains(&format!("</{tag}>")) {
            checks.push(CheckResult::ok(
                &format!("html_has_{label}"),
                format!("<{tag}> element present"),
            ));
        } else {
            checks.push(CheckResult::fail(
                &format!("html_has_{label}"),
                format!("missing <{tag}> element"),
            ));
        }
    }
    // Deterministic tag balance for the structural container tags.
    // Boundaries are respected so e.g. <header> does not count as <head>.
    for tag in [
        "html", "head", "body", "div", "section", "script", "style", "ul", "ol", "table",
    ] {
        let (opens, closes) = count_tag_boundaries(&lower, tag);
        if opens == closes {
            checks.push(CheckResult::ok(
                &format!("html_balanced_{tag}"),
                format!("<{tag}> opens {opens}, closes {closes}"),
            ));
        } else {
            checks.push(CheckResult::fail(
                &format!("html_balanced_{tag}"),
                format!("<{tag}> opens {opens}, closes {closes}"),
            ));
        }
    }
    output.push(format!("html length: {} bytes", content.len()));
}

fn check_code(
    content: &str,
    language: Option<&str>,
    checks: &mut Vec<CheckResult>,
    output: &mut Vec<String>,
) {
    if !content.trim().is_empty() {
        checks.push(CheckResult::ok(
            "code_non_empty",
            "content is not empty".to_string(),
        ));
    } else {
        checks.push(CheckResult::fail(
            "code_non_empty",
            "content is empty".to_string(),
        ));
    }
    let (opens, closes) = count_pairs(content, '{', '}');
    if opens == closes {
        checks.push(CheckResult::ok(
            "code_braces_balanced",
            format!("braces balanced ({opens} open, {closes} close)"),
        ));
    } else {
        checks.push(CheckResult::fail(
            "code_braces_balanced",
            format!("unbalanced braces ({opens} open, {closes} close)"),
        ));
    }
    let (opens, closes) = count_pairs(content, '(', ')');
    if opens == closes {
        checks.push(CheckResult::ok(
            "code_parens_balanced",
            format!("parentheses balanced ({opens} open, {closes} close)"),
        ));
    } else {
        checks.push(CheckResult::fail(
            "code_parens_balanced",
            format!("unbalanced parentheses ({opens} open, {closes} close)"),
        ));
    }
    let lang = language.unwrap_or("").to_ascii_lowercase();
    if lang.contains("solidity") || lang == "sol" {
        if content.contains("pragma solidity") && content.contains("SPDX-License-Identifier") {
            checks.push(CheckResult::ok(
                "code_solidity_header",
                "pragma and SPDX header present".to_string(),
            ));
        } else {
            checks.push(CheckResult::fail(
                "code_solidity_header",
                "missing pragma solidity or SPDX-License-Identifier".to_string(),
            ));
        }
        output.push("language: solidity".to_string());
    } else if !lang.is_empty() {
        output.push(format!("language: {lang}"));
    }
}

fn check_report(content: &str, checks: &mut Vec<CheckResult>, output: &mut Vec<String>) {
    let has_heading = content.lines().any(|l| l.trim_start().starts_with('#'));
    if has_heading {
        checks.push(CheckResult::ok(
            "report_has_heading",
            "report starts with a heading".to_string(),
        ));
    } else {
        checks.push(CheckResult::fail(
            "report_has_heading",
            "missing markdown heading".to_string(),
        ));
    }
    let words = content.split_whitespace().count();
    if words >= 50 {
        checks.push(CheckResult::ok(
            "report_min_words",
            format!("{words} words (min 50)"),
        ));
    } else {
        checks.push(CheckResult::fail(
            "report_min_words",
            format!("{words} words, min 50 required"),
        ));
    }
    let lines = content.lines().count();
    output.push(format!("report: {words} words, {lines} lines"));
}

fn count_pairs(content: &str, open: char, close: char) -> (usize, usize) {
    let mut opens = 0usize;
    let mut closes = 0usize;
    for c in content.chars() {
        if c == open {
            opens += 1;
        } else if c == close {
            closes += 1;
        }
    }
    (opens, closes)
}

/// Count `<tag ...>` openings and `</tag ...>` closings where the character
/// after the tag name is a boundary (`>`, whitespace or end of string).
fn count_tag_boundaries(content: &str, tag: &str) -> (usize, usize) {
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}");
    let mut opens = 0usize;
    let mut closes = 0usize;
    for (i, _) in content.match_indices(&open_pat) {
        let rest = &content[i + open_pat.len()..];
        if rest.starts_with('>') || rest.starts_with(char::is_whitespace) {
            opens += 1;
        }
    }
    for (i, _) in content.match_indices(&close_pat) {
        let rest = &content[i + close_pat.len()..];
        if rest.starts_with('>') || rest.starts_with(char::is_whitespace) {
            closes += 1;
        }
    }
    (opens, closes)
}

fn type_name(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "bool",
        serde_json::Value::Number(_) => "number",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "object",
    }
}

fn mission_verification_hash(
    v: &MissionVerification,
    checks: &[CheckResult],
    evidence_hash: &str,
) -> String {
    let mut canonical = String::new();
    canonical.push_str("mercury|mode-b|v1\n");
    canonical.push_str(&format!("task|{}\n", v.task_id));
    canonical.push_str(&format!("attempt|{}\n", v.attempt));
    canonical.push_str(&format!("kind|{:?}\n", v.kind));
    canonical.push_str(&format!("evidence|{}\n", evidence_hash));
    for c in checks {
        canonical.push_str(&format!("{}|{}|{}\n", c.name, c.passed, c.detail));
    }
    content_hash(&canonical)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const VAULT_ORIGINAL: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

contract AccessControlVault {
    address public owner;
    address public treasury;

    constructor() {
        owner = msg.sender;
        treasury = msg.sender;
    }

    function deposit() external payable {}

    // BUG: missing owner check.
    function setTreasury(address newTreasury) external {
        treasury = newTreasury;
    }

    function sweep() external {
        (bool ok,) = payable(treasury).call{value: address(this).balance}("");
        require(ok, "sweep failed");
    }

    function totalBalance() external view returns (uint256) {
        return address(this).balance;
    }
}
"#;

    const VAULT_PATCHED: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

contract AccessControlVault {
    address public owner;
    address public treasury;

    error NotOwner();

    constructor() {
        owner = msg.sender;
        treasury = msg.sender;
    }

    function deposit() external payable {}

    function setTreasury(address newTreasury) external {
        if (msg.sender != owner) revert NotOwner();
        treasury = newTreasury;
    }

    function sweep() external {
        if (msg.sender != owner) revert NotOwner();
        (bool ok,) = payable(treasury).call{value: address(this).balance}("");
        require(ok, "sweep failed");
    }

    function totalBalance() external view returns (uint256) {
        return address(this).balance;
    }
}
"#;

    // No imports: runs against a bare temp project without forge-std.
    const VAULT_INVARIANT_TEST: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {AccessControlVault} from "../src/AccessControlVault.sol";

contract Attacker {
    function attack(AccessControlVault vault) external {
        vault.setTreasury(address(0xdead));
    }
}

contract InvariantTest {
    AccessControlVault vault;

    function setUp() public {
        vault = new AccessControlVault();
    }

    function test_invariant_onlyOwnerCanChangeTreasury() public {
        Attacker attacker = new Attacker();
        bool reverted = false;
        try attacker.attack(vault) {
            // Attack succeeded: access control is missing.
        } catch {
            reverted = true;
        }
        // On the patched contract the attack reverts and the treasury is
        // untouched; on the original the treasury was changed by the attacker.
        if (!reverted) {
            assert(vault.treasury() == address(this));
        }
    }
}
"#;

    const VAULT_FUNCTIONAL_TEST: &str = r#"// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import {AccessControlVault} from "../src/AccessControlVault.sol";

contract FunctionalTest {
    AccessControlVault vault;

    function setUp() public {
        vault = new AccessControlVault();
    }

    function test_depositWorks() public payable {
        vault.deposit{value: 1 ether}();
        assert(vault.totalBalance() == 1 ether);
    }
}
"#;

    #[test]
    fn keccak_matches_known_vectors() {
        // Vectors that `cast keccak` reproduces for the same UTF-8 input.
        assert_eq!(
            content_hash(""),
            "0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
        );
        assert_eq!(
            content_hash("hello"),
            "0x1c8aff950685c2ed4bc3174f3472287b56d9517b9c948127319a09a7a36deac8"
        );
    }

    #[test]
    fn parse_forge_json_flat_old_vocabulary() {
        let raw = r#"{
            "test_invariant()": {"status": "fail", "reason": "Panic", "success": false, "kind": {"Standard": 0}},
            "test_deposit()": {"status": "pass", "success": true, "kind": {"Standard": 0}}
        }"#;
        let outcomes = parse_forge_json(raw).unwrap();
        assert_eq!(outcomes.len(), 2);
        assert_eq!(outcomes[0].status, TestStatus::Pass);
        assert_eq!(outcomes[1].status, TestStatus::Fail);
        assert_eq!(outcomes[1].reason.as_deref(), Some("Panic"));
    }

    #[test]
    fn parse_forge_json_flat_new_vocabulary() {
        let raw = r#"{
            "InvariantTest.test_invariant()": {"status": "Failure", "reason": null},
            "FunctionalTest.test_deposit()": {"status": "Success"}
        }"#;
        let outcomes = parse_forge_json(raw).unwrap();
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes.iter().all(|o| o.name.contains(".test_")));
        let fail = outcomes
            .iter()
            .find(|o| o.status == TestStatus::Fail)
            .unwrap();
        assert!(fail.name.contains("invariant"));
    }

    #[test]
    fn parse_forge_json_nested_suites() {
        let raw = r#"{
            "test/InvariantTest.t.sol:InvariantTest": {
                "test_invariant()": {"status": "fail"}
            },
            "test/FunctionalTest.t.sol:FunctionalTest": {
                "test_deposit()": {"status": "pass"}
            }
        }"#;
        let outcomes = parse_forge_json(raw).unwrap();
        assert_eq!(outcomes.len(), 2);
    }

    #[test]
    fn parse_forge_json_legacy_success_field() {
        let raw = r#"{"test_a()": {"success": true, "gas_used": 21000}}"#;
        let outcomes = parse_forge_json(raw).unwrap();
        assert_eq!(outcomes[0].status, TestStatus::Pass);
    }

    #[test]
    fn parse_forge_json_empty_is_error() {
        assert!(parse_forge_json("{}").is_err());
        assert!(parse_forge_json("not json").is_err());
    }

    #[test]
    fn split_tests_invariant_naming() {
        let outcomes = vec![
            TestOutcome {
                name: "test_invariant_onlyOwner()".into(),
                status: TestStatus::Fail,
                reason: None,
            },
            TestOutcome {
                name: "test_deposit()".into(),
                status: TestStatus::Pass,
                reason: None,
            },
        ];
        let (inv, func) = split_tests(&outcomes);
        assert_eq!(inv.len(), 1);
        assert_eq!(func.len(), 1);
    }

    #[test]
    fn split_tests_falls_back_to_all_invariant() {
        let outcomes = vec![TestOutcome {
            name: "test_anything()".into(),
            status: TestStatus::Fail,
            reason: None,
        }];
        let (inv, func) = split_tests(&outcomes);
        assert_eq!(inv.len(), 1);
        assert!(func.is_empty());
    }

    #[test]
    fn mode_b_json_validation() {
        let v =
            MissionVerification::new(7, 1, DeliverableKind::Json, r#"{"name":"acme","price":9}"#)
                .with_required_keys(&["name", "price"]);
        let report = verify_mission(&v).unwrap();
        assert!(report.passed);
        assert_eq!(report.kind, VerificationKind::Checks);
        assert!(report.verification_hash.starts_with("0x"));
        // Evidence hash is deterministic.
        assert_eq!(
            report.verification_hash,
            verify_mission(&v).unwrap().verification_hash
        );
    }

    #[test]
    fn mode_b_json_rejects_missing_key_and_invalid() {
        let bad = MissionVerification::new(7, 1, DeliverableKind::Json, r#"{"name":"acme"}"#)
            .with_required_keys(&["price"]);
        assert!(!verify_mission(&bad).unwrap().passed);

        let invalid = MissionVerification::new(7, 1, DeliverableKind::Json, "{nope");
        assert!(!verify_mission(&invalid).unwrap().passed);
    }

    #[test]
    fn mode_b_html_validation() {
        let good = MissionVerification::new(
            8,
            1,
            DeliverableKind::Html,
            "<!DOCTYPE html><html><head><title>t</title></head><body><div>x</div></body></html>",
        );
        assert!(verify_mission(&good).unwrap().passed);

        let unbalanced = MissionVerification::new(
            8,
            1,
            DeliverableKind::Html,
            "<html><body><div>x</body></html>",
        );
        assert!(!verify_mission(&unbalanced).unwrap().passed);
    }

    #[test]
    fn mode_b_code_validation() {
        let solidity = MissionVerification::new(9, 1, DeliverableKind::Code, "// SPDX-License-Identifier: MIT\npragma solidity ^0.8.24;\ncontract A { function f() external {} }")
            .with_language("solidity");
        assert!(verify_mission(&solidity).unwrap().passed);

        let unbalanced = MissionVerification::new(
            9,
            1,
            DeliverableKind::Code,
            "contract A { function f() external {",
        )
        .with_language("solidity");
        assert!(!verify_mission(&unbalanced).unwrap().passed);
    }

    #[test]
    fn mode_b_report_validation() {
        let report = MissionVerification::new(
            10,
            1,
            DeliverableKind::Report,
            "# Report\n\nLorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.",
        );
        assert!(verify_mission(&report).unwrap().passed);

        let short = MissionVerification::new(10, 1, DeliverableKind::Report, "# Tiny");
        assert!(!verify_mission(&short).unwrap().passed);
    }

    #[test]
    fn report_serializes_to_contract_shape() {
        let v = MissionVerification::new(1, 1, DeliverableKind::Json, r#"{"a":1}"#);
        let report = verify_mission(&v).unwrap();
        let json: serde_json::Value = serde_json::from_str(&report.to_json().unwrap()).unwrap();
        assert_eq!(json["taskId"], 1);
        assert_eq!(json["kind"], "checks");
        assert!(json["verificationHash"].as_str().unwrap().starts_with("0x"));
        assert!(json["checks"].is_array());
    }

    #[test]
    fn write_project_creates_expected_files() {
        let dir = std::env::temp_dir().join("mercury-verify-test-layout");
        let _ = fs::remove_dir_all(&dir);
        write_project(
            &dir,
            "Target",
            "contract Target {}",
            "contract InvariantTest {}",
            None,
        )
        .unwrap();
        assert!(dir.join("foundry.toml").is_file());
        assert!(dir.join("src/Target.sol").is_file());
        assert!(dir.join("test/InvariantTest.t.sol").is_file());
        let toml = fs::read_to_string(dir.join("foundry.toml")).unwrap();
        assert!(toml.contains(&format!("solc_version = \"{DEFAULT_SOLC_VERSION}\"")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_project_provisions_shim_forge_std_when_needed() {
        let dir = std::env::temp_dir().join("mercury-verify-test-shim");
        let _ = fs::remove_dir_all(&dir);
        let test = "import {Test} from \"forge-std/Test.sol\";\ncontract T is Test {}";
        write_project(&dir, "Target", "contract Target {}", test, None).unwrap();
        assert!(dir.join("lib/forge-std/src/Test.sol").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_dir_is_deterministic() {
        assert_eq!(project_dir(3, 2), project_dir(3, 2));
        assert_ne!(project_dir(3, 2), project_dir(3, 3));
    }

    #[test]
    fn locate_forge_detects_system_and_path_installs() {
        let dir = std::env::temp_dir().join(format!("mercury-locate-forge-{}", std::process::id()));
        let home = dir.join("home");
        let path_bin = dir.join("path-bin");
        let system_bin = dir.join("usr-local-bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&path_bin).unwrap();
        std::fs::create_dir_all(&system_bin).unwrap();
        let path_forge = path_bin.join("forge");
        std::fs::write(&path_forge, b"#!/bin/sh\n").unwrap();

        let via_path =
            locate_forge_in(None, None, Some(&home), Some(path_bin.as_os_str()), &[]).unwrap();
        assert_eq!(via_path, path_forge);

        let system_forge = system_bin.join("forge");
        std::fs::write(&system_forge, b"#!/bin/sh\n").unwrap();
        let via_system = locate_forge_in(
            None,
            None,
            Some(&home),
            Some(home.as_os_str()),
            &[&system_forge],
        )
        .unwrap();
        assert_eq!(via_system, system_forge);
        assert!(SYSTEM_FORGE_PATHS.contains(&"/usr/local/bin/forge"));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn locate_forge_explicit_missing_path_does_not_fall_back() {
        let dir = std::env::temp_dir().join(format!(
            "mercury-locate-forge-missing-{}",
            std::process::id()
        ));
        let path_bin = dir.join("path-bin");
        std::fs::create_dir_all(&path_bin).unwrap();
        let path_forge = path_bin.join("forge");
        std::fs::write(&path_forge, b"#!/bin/sh\n").unwrap();
        let missing = dir.join("missing-forge");
        let err = locate_forge_in(Some(&missing), None, None, Some(path_bin.as_os_str()), &[])
            .unwrap_err();
        assert!(matches!(err, VerifierError::ForgeNotFound { .. }));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Full Mode A proof + remediation against the real local EVM runner.
    /// Skipped automatically when forge is not installed.
    #[test]
    fn mode_a_end_to_end_with_real_forge() {
        let Ok(forge) = locate_forge(None) else {
            eprintln!("skipping: forge not installed");
            return;
        };

        // 1. Finding proof: invariant must fail on the original.
        let proof = AuditVerification::new(
            42,
            1,
            "AccessControlVault",
            VAULT_ORIGINAL,
            VAULT_INVARIANT_TEST,
        )
        .with_forge(forge.clone());
        let report = verify_audit(&proof).unwrap();
        assert!(
            report.passed,
            "finding should be proven: {:#?}",
            report.checks
        );
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.name == "invariant_fails_on_original" && c.passed)
        );

        // 2. Remediation: same invariant plus functional tests on the patch.
        let remediation = AuditVerification::new(
            42,
            2,
            "AccessControlVault",
            VAULT_ORIGINAL,
            VAULT_INVARIANT_TEST,
        )
        .with_forge(forge)
        .with_patch(VAULT_PATCHED)
        .with_functional_test(VAULT_FUNCTIONAL_TEST);
        let report = verify_audit(&remediation).unwrap();
        assert!(
            report.passed,
            "remediation should pass: {:#?}",
            report.checks
        );
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.name == "invariant_holds_on_patched" && c.passed)
        );
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.name == "functional_tests_pass_on_patched" && c.passed)
        );

        // 3. Determinism: identical inputs, identical report hash.
        let again = verify_audit(&remediation).unwrap();
        assert_eq!(report.verification_hash, again.verification_hash);
    }

    /// A bad patch (no actual fix) must be rejected.
    #[test]
    fn mode_a_rejects_bad_patch_with_real_forge() {
        let Ok(forge) = locate_forge(None) else {
            eprintln!("skipping: forge not installed");
            return;
        };
        let bad = AuditVerification::new(
            43,
            1,
            "AccessControlVault",
            VAULT_ORIGINAL,
            VAULT_INVARIANT_TEST,
        )
        .with_forge(forge)
        .with_patch(VAULT_ORIGINAL); // "patched" == original: invariant still fails.
        let report = verify_audit(&bad).unwrap();
        assert!(!report.passed);
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.name == "invariant_holds_on_patched" && !c.passed)
        );
    }
}

#[test]
fn truncation_preserves_utf8_boundaries() {
    assert_eq!(truncate("aéb", 2), "a...");
}
