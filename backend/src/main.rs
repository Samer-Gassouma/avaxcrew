//! MERCURY command-line interface.
//!
//! `serve` runs the HTTP + WebSocket API. `status` and `run` print a crisp,
//! column-aligned summary for humans; pass `--json` to either command for the
//! raw machine-readable payload (the exact JSON the HTTP API returns).

use clap::Parser;
use mercury::{api, config::Config, relayer::Relayer};
use serde_json::{json, Value};

/// Label gutter width for the human-readable summaries.
const LABEL_WIDTH: usize = 14;

#[derive(Parser)]
enum Command {
    /// Serve the Mercury API (HTTP + WebSocket).
    Serve {
        /// Override the configured listen port.
        #[arg(long)]
        port: Option<u16>,
    },
    /// Show backend, chain, and contract status.
    Status {
        /// Print the raw JSON status payload instead of the summary.
        #[arg(long)]
        json: bool,
    },
    /// Run a mission end to end and print the outcome.
    Run {
        /// Mission mode: "audit" (Mode A) or "mission" (Mode B).
        #[arg(long, value_parser = ["audit", "mission"])]
        mode: String,
        /// Natural-language mission prompt.
        #[arg(long)]
        prompt: String,
        /// Mission budget in AVAX (decimal string).
        #[arg(long)]
        budget: String,
        /// Print the raw JSON mission payload instead of the summary.
        #[arg(long)]
        json: bool,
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
        Command::Status { json } => {
            let status = api::status(&relay).await;
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
            } else {
                print!("{}", status_summary(&status));
            }
        }
        Command::Run {
            mode,
            prompt,
            budget,
            json: as_json,
        } => {
            let request = serde_json::from_value(json!({
                "mode": mode,
                "prompt": prompt,
                "budgetAvax": budget,
            }))?;
            let result = api::run(relay, request).await?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                print!("{}", mission_summary(&result));
            }
        }
    }
    Ok(())
}

/// One aligned "label  value" line; values start at column [`LABEL_WIDTH`].
fn row(label: &str, value: &str) -> String {
    format!("{label:<LABEL_WIDTH$}{value}\n")
}

/// One indented aligned "label  value" line (10-column label gutter).
fn kv(label: &str, value: &str) -> String {
    format!("  {label:<10}{value}\n")
}

/// A string field, or "" when missing/null.
fn text_of<'a>(value: &'a Value, key: &'a str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// An address field, or "not configured" when unset.
fn address_of(value: &Value, key: &str) -> String {
    let address = text_of(value, key);
    if address.is_empty() {
        "not configured".to_string()
    } else {
        address.to_string()
    }
}

/// Insert thousands separators into a number (58123456 → "58,123,456").
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Truncate to at most `max` characters (multibyte-safe), marking the cut.
fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
        cut.push('…');
        cut
    }
}

/// Human-readable, column-aligned summary of `mercury status`.
fn status_summary(s: &Value) -> String {
    let network = text_of(s, "network");
    let chain_id = s.get("chainId").and_then(Value::as_u64).unwrap_or(0);
    let engine = text_of(s, "engineMode");
    let forced = s
        .get("forceSimulated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let port = s.get("port").and_then(Value::as_u64).unwrap_or(0);
    let mut out = String::new();
    out.push_str(&row("network", &format!("{network} (chain {chain_id})")));
    match s.get("blockNumber").and_then(Value::as_u64) {
        Some(block) => out.push_str(&row("rpc", &format!("reachable · block {}", grouped(block)))),
        None => out.push_str(&row("rpc", "unreachable")),
    }
    let engine_label = if forced {
        format!("{engine} (forced)")
    } else {
        engine.to_string()
    };
    out.push_str(&row("engine", &engine_label));
    out.push_str(&row("registry", &address_of(s, "registryAddress")));
    out.push_str(&row("escrow", &address_of(s, "escrowAddress")));
    out.push_str(&row("buyer", &address_of(s, "buyerAddress")));
    out.push_str(&row("port", &port.to_string()));
    out
}

/// "pass" / "fail" from the task's latest verification report, "—" if none.
fn verification_mark(task: &Value) -> &'static str {
    task.get("verifications")
        .and_then(Value::as_array)
        .and_then(|reports| reports.last())
        .and_then(|report| report.get("passed"))
        .and_then(Value::as_bool)
        .map(|passed| if passed { "pass" } else { "fail" })
        .unwrap_or("—")
}

/// Human-readable, column-aligned summary of a `mercury run` mission.
fn mission_summary(m: &Value) -> String {
    let status = m
        .get("status")
        .or_else(|| m.get("phase"))
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let simulated = m
        .get("simulated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut out = format!(
        "{} · {} · {}{}\n",
        text_of(m, "id"),
        text_of(m, "mode"),
        status,
        if simulated { " · simulated" } else { "" },
    );
    out.push_str(&kv("title", &truncate(text_of(m, "title"), 60)));
    out.push_str(&kv("budget", &format!("{} AVAX", text_of(m, "budgetAvax"))));
    if let Some(target) = m.get("targetId").and_then(Value::as_str) {
        out.push_str(&kv("target", target));
    }
    if let Some(error) = m.get("error").and_then(Value::as_str) {
        out.push_str(&kv("error", error));
    }

    if let Some(tasks) = m
        .get("tasks")
        .and_then(Value::as_array)
        .filter(|tasks| !tasks.is_empty())
    {
        out.push_str(&format!("\ntasks ({})\n", tasks.len()));
        out.push_str(&format!(
            "  {:<3}{:<10}{:<10}{:<7}title\n",
            "#", "kind", "status", "verify"
        ));
        for task in tasks {
            out.push_str(&format!(
                "  {:<3}{:<10}{:<10}{:<7}{}\n",
                task.get("taskId").and_then(Value::as_u64).unwrap_or(0),
                text_of(task, "kind"),
                text_of(task, "status"),
                verification_mark(task),
                truncate(text_of(task, "title"), 48),
            ));
        }
    }

    if let Some(findings) = m
        .get("findings")
        .and_then(Value::as_array)
        .filter(|findings| !findings.is_empty())
    {
        out.push_str(&format!("\nfindings ({})\n", findings.len()));
        for finding in findings {
            let flags = format!(
                "{} · {}",
                if finding
                    .get("proven")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    "proven"
                } else {
                    "unproven"
                },
                if finding
                    .get("remediated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    "remediated"
                } else {
                    "open"
                },
            );
            out.push_str(&format!(
                "  {:<6}{:<8}{:<22}{}\n",
                text_of(finding, "id"),
                text_of(finding, "severity"),
                flags,
                truncate(text_of(finding, "title"), 44),
            ));
        }
    }

    if let Some(ledger) = m
        .get("ledger")
        .and_then(Value::as_array)
        .filter(|ledger| !ledger.is_empty())
    {
        out.push_str(&format!("\nledger ({})\n", ledger.len()));
        for entry in ledger {
            let anchor = match entry.get("blockNumber").and_then(Value::as_u64) {
                Some(block) => format!("#{block}"),
                None => "sim".to_string(),
            };
            out.push_str(&format!(
                "  {:<22}{:<10}{} AVAX\n",
                text_of(entry, "step"),
                anchor,
                text_of(entry, "valueAvax"),
            ));
        }
    }

    if let Some(items) = m
        .get("deliverables")
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty())
    {
        out.push_str(&format!("\ndeliverables ({})\n", items.len()));
        for (index, item) in items.iter().enumerate() {
            let hash = text_of(item, "deliverableHash");
            let suffix = if hash.is_empty() {
                String::new()
            } else {
                format!("{}…", hash.chars().take(10).collect::<String>())
            };
            out.push_str(&format!(
                "  {:<3}{:<9}{:<44}{suffix}\n",
                index + 1,
                text_of(item, "kind"),
                truncate(text_of(item, "title"), 42),
            ));
        }
    }

    if let Some(result) = m.get("result").filter(|result| !result.is_null()) {
        out.push_str("\nresult\n");
        out.push_str(&kv(
            "spent",
            &format!("{} AVAX", text_of(result, "spentAvax")),
        ));
        out.push_str(&kv(
            "refunded",
            &format!("{} AVAX", text_of(result, "refundedAvax")),
        ));
        if let Some(summary) = result.get("summary").and_then(Value::as_str) {
            out.push_str(&format!("  {summary}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn status_summary_is_aligned_and_complete() {
        let status = json!({
            "ok": true,
            "network": "Fuji",
            "chainId": 43113,
            "blockNumber": 58123456,
            "registryAddress": null,
            "escrowAddress": "0xEscrow0000000000000000000000000000000000",
            "buyerAddress": "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8",
            "forceSimulated": true,
            "engineMode": "simulated",
            "port": 8000,
        });
        let out = status_summary(&status);
        let rows: Vec<(&str, &str)> = out
            .lines()
            .map(|line| (line[..LABEL_WIDTH].trim(), &line[LABEL_WIDTH..]))
            .collect();
        assert_eq!(
            rows,
            [
                ("network", "Fuji (chain 43113)"),
                ("rpc", "reachable · block 58,123,456"),
                ("engine", "simulated (forced)"),
                ("registry", "not configured"),
                ("escrow", "0xEscrow0000000000000000000000000000000000"),
                ("buyer", "0x7C831537881C6c6C2a3996B21baD591FF6C07Bd8"),
                ("port", "8000"),
            ]
        );
    }

    #[test]
    fn status_summary_handles_unreachable_rpc() {
        let status = json!({
            "ok": false,
            "network": "Fuji",
            "chainId": 43113,
            "blockNumber": null,
            "registryAddress": null,
            "escrowAddress": null,
            "buyerAddress": "0xBuyer",
            "forceSimulated": false,
            "engineMode": "simulated",
            "port": 8000,
        });
        let out = status_summary(&status);
        let rows: Vec<(&str, &str)> = out
            .lines()
            .map(|line| (line[..LABEL_WIDTH].trim(), &line[LABEL_WIDTH..]))
            .collect();
        assert!(rows.contains(&("rpc", "unreachable")));
        assert!(rows.contains(&("engine", "simulated")));
        assert!(rows.contains(&("registry", "not configured")));
        assert!(rows.contains(&("escrow", "not configured")));
    }

    #[test]
    fn mission_summary_renders_tasks_findings_ledger_and_result() {
        let mission = json!({
            "id": "m_01",
            "mode": "audit",
            "status": "settled",
            "simulated": true,
            "title": "Fix the access-control vault",
            "budgetAvax": "1",
            "targetId": "access-control-vault",
            "tasks": [{
                "taskId": 1,
                "kind": "audit",
                "status": "Completed",
                "title": "Detect unauthorized treasury changes",
                "verifications": [{"passed": true}],
            }],
            "findings": [{
                "id": "F-001",
                "severity": "high",
                "title": "Unauthorized treasury sweep",
                "proven": true,
                "remediated": true,
            }],
            "ledger": [
                {"step": "mission.created", "valueAvax": "0", "blockNumber": null},
                {"step": "task.settled", "valueAvax": "0.01", "blockNumber": 42},
            ],
            "deliverables": [{
                "kind": "report",
                "title": "Audit report",
                "deliverableHash": "0x1234abcd5678",
            }],
            "result": {
                "summary": "All invariants hold.",
                "spentAvax": "0.01",
                "refundedAvax": "0.99",
            },
        });
        let out = mission_summary(&mission);
        assert!(out.starts_with("m_01 · audit · settled · simulated\n"));
        assert!(out.contains("  title     Fix the access-control vault\n"));
        assert!(out.contains("  budget    1 AVAX\n"));
        assert!(out.contains("  target    access-control-vault\n"));
        assert!(out.contains("tasks (1)\n"));
        assert!(out.contains(
            "  1  audit     Completed pass   Detect unauthorized treasury changes\n"
        ));
        assert!(out.contains("findings (1)\n"));
        assert!(out.contains("F-001"));
        assert!(out.contains("high"));
        assert!(out.contains("proven · remediated"));
        assert!(out.contains("Unauthorized treasury sweep"));
        assert!(out.contains("ledger (2)\n"));
        assert!(out.contains(&format!(
            "  {:<22}{:<10}0 AVAX\n",
            "mission.created", "sim"
        )));
        assert!(out.contains(&format!(
            "  {:<22}{:<10}0.01 AVAX\n",
            "task.settled", "#42"
        )));
        assert!(out.contains("deliverables (1)\n"));
        assert!(out.contains("report"));
        assert!(out.contains("Audit report"));
        assert!(out.contains("0x1234abcd…"));
        assert!(out.contains("result\n"));
        assert!(out.contains("  spent     0.01 AVAX\n"));
        assert!(out.contains("  refunded  0.99 AVAX\n"));
        assert!(out.contains("All invariants hold."));
    }

    #[test]
    fn mission_summary_surfaces_errors_without_sections() {
        let mission = json!({
            "id": "m_02",
            "mode": "mission",
            "status": "error",
            "title": "Build a vault",
            "budgetAvax": "0.1",
            "tasks": [],
            "ledger": [],
            "deliverables": [],
            "error": "Mission deadline exceeded",
        });
        let out = mission_summary(&mission);
        assert!(out.starts_with("m_02 · mission · error\n"));
        assert!(out.contains("  error     Mission deadline exceeded\n"));
        assert!(!out.contains("tasks"));
        assert!(!out.contains("ledger"));
    }

    #[test]
    fn truncate_is_multibyte_safe() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("short", 5), "short");
        assert_eq!(truncate("0123456789", 5), "0123…");
        assert_eq!(truncate("héllo wörld", 6), "héllo…");
    }
}