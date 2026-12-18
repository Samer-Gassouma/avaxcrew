#!/usr/bin/env python3
"""Verify the deployed MERCURY stack end to end.

Checks performed:
  1. Frontend responds HTTP 200 and its built JS bundle references the
     expected backend URL.
  2. Backend /health reports Fuji chain 43113 with contracts configured.
  3. Backend /api/agents returns the registered specialist roster.
  4. Backend /api/missions returns the mission list.
  5. Launches a Mode A (access-control-vault audit) mission and a Mode B
     (autonomous mission) mission against the backend.
  6. Polls both missions until they settle.
  7. Verifies forge/checks verification passed for every task.
  8. Verifies the mission budget reconciles: spent + refunded == budget and
     spent == sum of completed task prices.
  9. Reports honestly whether each mission is simulated (ledger blockNumber
     null) and checks that the simulated flag is consistent with the ledger.

Uses only the Python standard library. Prints PASS/FAIL for every check and
exits 0 only when all checks pass.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from decimal import Decimal, InvalidOperation

DEFAULT_FRONTEND_URL = "https://nuclear-joke-footwear-optimum.trycloudflare.com"
DEFAULT_BACKEND_URL = "https://nuclear-joke-footwear-optimum.trycloudflare.com"
FUJI_CHAIN_ID = 43113
MODE_A_BUDGET_AVAX = "0.5"
MODE_B_BUDGET_AVAX = "0.4"

MODE_A_PAYLOAD = {
    "mode": "audit",
    "title": "Smart-Contract Invariant Audit & Auto-Remediation",
    "prompt": (
        "Audit the benchmark contract access-control-vault: review the code, "
        "write a Foundry invariant test for its core safety property, run it "
        "against the unmodified contract to prove the finding on the EVM, then "
        "propose a minimal patch and re-run the same invariant test plus the "
        "original functional tests. Accept the patch only if the invariant now "
        "holds and normal behaviour still passes."
    ),
    "budgetAvax": MODE_A_BUDGET_AVAX,
    "targetId": "access-control-vault",
}

MODE_B_PAYLOAD = {
    "mode": "mission",
    "title": "Autonomous Startup Launch",
    "prompt": (
        "Research three competitors for an AI startup landing page, build the "
        "page, verify it works."
    ),
    "budgetAvax": MODE_B_BUDGET_AVAX,
}


class Results:
    def __init__(self) -> None:
        self.checks: list[tuple[str, bool, str]] = []
        self.failed = 0
        self.passed = 0

    def record(self, name: str, passed: bool, detail: str = "") -> bool:
        status = "PASS" if passed else "FAIL"
        suffix = f": {detail}" if detail else ""
        print(f"[{status}] {name}{suffix}", flush=True)
        self.checks.append((name, passed, detail))
        if passed:
            self.passed += 1
        else:
            self.failed += 1
        return passed

    def note(self, message: str) -> None:
        print(f"[NOTE] {message}", flush=True)

    def info(self, message: str) -> None:
        print(f"[INFO] {message}", flush=True)


def fetch(
    url: str,
    method: str = "GET",
    payload: dict | None = None,
    headers: dict | None = None,
    timeout: float = 30.0,
) -> tuple[int | None, bytes, dict, str | None]:
    """Perform an HTTP request and return (status, body, headers, error)."""
    request_headers = {
        "Accept": "application/json, text/html;q=0.9, */*;q=0.8",
        "User-Agent": "mercury-live-stack-verifier/1.0",
    }
    if headers:
        request_headers.update(headers)
    data = None
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        request_headers.setdefault("Content-Type", "application/json")
    req = urllib.request.Request(url, data=data, headers=request_headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return resp.status, resp.read(), dict(resp.headers), None
    except urllib.error.HTTPError as exc:
        try:
            body = exc.read()
        except Exception:
            body = b""
        return exc.code, body, dict(exc.headers or {}), None
    except Exception as exc:  # network/DNS/TLS/timeout
        return None, b"", {}, f"{type(exc).__name__}: {exc}"


def parse_json(raw: bytes) -> tuple[dict | None, str | None]:
    try:
        value = json.loads(raw.decode("utf-8"))
    except Exception as exc:
        return None, f"{type(exc).__name__}: {exc}"
    if not isinstance(value, dict):
        return None, f"expected JSON object, got {type(value).__name__}"
    return value, None


def parse_decimal(value: object) -> Decimal | None:
    if value is None:
        return None
    try:
        result = Decimal(str(value))
    except (InvalidOperation, ValueError):
        return None
    if not result.is_finite():
        return None
    return result


def check_frontend(frontend_url: str, expected_backend: str, results: Results) -> None:
    print("\n== Frontend ==", flush=True)
    url = frontend_url.rstrip("/") + "/"
    status, raw, _, err = fetch(url, timeout=30.0)
    if err:
        results.record("frontend responds HTTP 200", False, f"request error: {err}")
        return
    results.record("frontend responds HTTP 200", status == 200, f"HTTP {status}")
    if status != 200:
        return

    html = raw.decode("utf-8", errors="replace")
    script_paths = re.findall(r'/_next/static/[^"\'\s<>]+\.js', html)
    # Preserve order while deduplicating.
    script_paths = list(dict.fromkeys(script_paths))
    if not script_paths:
        results.record(
            "frontend built JS references expected backend",
            False,
            "no /_next/static/*.js scripts found in frontend HTML",
        )
        return

    fetched = 0
    failed_fetches = 0
    containing: list[str] = []
    trycloudflare_urls: set[str] = set()
    for path in script_paths:
        js_url = urllib.parse.urljoin(url, path)
        js_status, js_raw, _, js_err = fetch(js_url, timeout=30.0)
        if js_err or js_status != 200:
            failed_fetches += 1
            results.note(f"could not fetch JS chunk {path}: {js_err or f'HTTP {js_status}'}")
            continue
        fetched += 1
        text = js_raw.decode("utf-8", errors="replace")
        if expected_backend in text:
            containing.append(os.path.basename(path))
        trycloudflare_urls.update(
            re.findall(r"https://[A-Za-z0-9.-]+\.trycloudflare\.com", text)
        )

    if fetched == 0:
        results.record(
            "frontend built JS references expected backend",
            False,
            "no JS chunks could be fetched",
        )
        return

    found = bool(containing)
    detail = (
        f"found in {', '.join(containing)} ({fetched} JS chunk(s) inspected)"
        if found
        else f"expected {expected_backend} not found in {fetched} JS chunk(s)"
    )
    if not found and trycloudflare_urls:
        detail += f"; trycloudflare URLs present: {', '.join(sorted(trycloudflare_urls))}"
    # A chunk fetch failure does not necessarily hide the reference if another
    # chunk contains it, but stale/missing chunks are still worth reporting.
    passed = found and failed_fetches == 0
    if found and failed_fetches:
        detail += f"; {failed_fetches} JS chunk(s) failed to load"
    results.record("frontend built JS references expected backend", passed, detail)
    if failed_fetches:
        results.record(
            "all frontend JS chunks load HTTP 200",
            False,
            f"{failed_fetches} of {len(script_paths)} chunk(s) failed",
        )
    else:
        results.record(
            "all frontend JS chunks load HTTP 200",
            True,
            f"{fetched}/{len(script_paths)} chunk(s) loaded",
        )


def check_backend_health(backend_url: str, results: Results) -> None:
    print("\n== Backend health ==", flush=True)
    url = backend_url.rstrip("/") + "/health"
    status, raw, _, err = fetch(url, timeout=30.0)
    if err:
        results.record("backend /health responds HTTP 200", False, f"request error: {err}")
        return
    results.record("backend /health responds HTTP 200", status == 200, f"HTTP {status}")
    if status != 200:
        return
    body, parse_err = parse_json(raw)
    if parse_err:
        results.record("backend /health returns JSON", False, parse_err)
        return
    assert body is not None
    results.record("backend /health returns JSON", True)

    ok = body.get("ok")
    chain_id = body.get("chain_id", body.get("chainId"))
    contracts = body.get("contracts_configured")
    block_number = body.get("blockNumber")
    forge_available = body.get("forgeAvailable")
    rpc_mode = body.get("rpc_mode")
    results.record(
        "backend /health ok=true and chain_id=43113",
        ok is True and str(chain_id) == str(FUJI_CHAIN_ID),
        f"ok={ok}, chain_id={chain_id}",
    )
    results.record(
        "backend /health contracts_configured=true",
        contracts is True,
        f"contracts_configured={contracts}, blockNumber={block_number}, "
        f"forgeAvailable={forge_available}, rpc_mode={rpc_mode}",
    )


def check_agents(backend_url: str, results: Results) -> None:
    print("\n== Backend agents ==", flush=True)
    status, raw, _, err = fetch(backend_url.rstrip("/") + "/api/agents", timeout=30.0)
    if err:
        results.record("GET /api/agents responds HTTP 200", False, f"request error: {err}")
        return
    results.record("GET /api/agents responds HTTP 200", status == 200, f"HTTP {status}")
    if status != 200:
        return
    body, parse_err = parse_json(raw)
    if parse_err:
        results.record("GET /api/agents returns agents array", False, parse_err)
        return
    assert body is not None
    agents = body.get("agents")
    if not isinstance(agents, list):
        results.record("GET /api/agents returns agents array", False, "agents is not an array")
        return
    roles = [str(a.get("role") or a.get("name") or "?") for a in agents if isinstance(a, dict)]
    detail = f"{len(agents)} agent(s)"
    if roles:
        detail += f": {', '.join(roles)}"
    results.record("GET /api/agents returns agents array", True, detail)
    results.record("GET /api/agents roster is non-empty", len(agents) > 0, detail)


def check_missions_list(backend_url: str, results: Results) -> None:
    print("\n== Backend missions list ==", flush=True)
    status, raw, _, err = fetch(backend_url.rstrip("/") + "/api/missions", timeout=30.0)
    if err:
        results.record("GET /api/missions responds HTTP 200", False, f"request error: {err}")
        return
    results.record("GET /api/missions responds HTTP 200", status == 200, f"HTTP {status}")
    if status != 200:
        return
    body, parse_err = parse_json(raw)
    if parse_err:
        results.record("GET /api/missions returns missions array", False, parse_err)
        return
    assert body is not None
    missions = body.get("missions")
    if not isinstance(missions, list):
        results.record("GET /api/missions returns missions array", False, "missions is not an array")
        return
    results.record(
        "GET /api/missions returns missions array",
        True,
        f"{len(missions)} mission(s) present before launch",
    )


def launch_mission(
    backend_url: str,
    label: str,
    payload: dict,
    token: str | None,
    results: Results,
) -> str | None:
    print(f"\n== Launch {label} ==", flush=True)
    headers = {}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    status, raw, _, err = fetch(
        backend_url.rstrip("/") + "/api/missions",
        method="POST",
        payload=payload,
        headers=headers,
        timeout=60.0,
    )
    if err:
        results.record(f"POST /api/missions ({label})", False, f"request error: {err}")
        return None
    if status not in (200, 201, 202):
        detail = f"HTTP {status}"
        body, _ = parse_json(raw)
        if body:
            error = body.get("error")
            if isinstance(error, dict):
                detail += f" {error.get('code', '')}: {error.get('message', '')}"
            elif error:
                detail += f" {error}"
        results.record(f"POST /api/missions ({label}) accepted", False, detail)
        return None
    body, parse_err = parse_json(raw)
    if parse_err or body is None:
        results.record(f"POST /api/missions ({label}) accepted", False, parse_err or "no body")
        return None
    mission_id = body.get("missionId")
    if not isinstance(mission_id, str) or not mission_id:
        results.record(
            f"POST /api/missions ({label}) accepted",
            False,
            f"HTTP {status} without missionId",
        )
        return None
    results.record(
        f"POST /api/missions ({label}) accepted",
        True,
        f"HTTP {status}, missionId={mission_id}, wsUrl={body.get('wsUrl')}",
    )
    return mission_id


def is_terminal(mission: dict) -> bool:
    status = str(mission.get("status", "")).lower()
    phase = str(mission.get("phase", "")).lower()
    return status in {"settled", "error"} or phase in {"completed", "refunded", "error"}


def poll_missions(
    backend_url: str,
    launched: dict[str, str],
    timeout: float,
    interval: float,
    results: Results,
) -> tuple[dict[str, dict], dict[str, str]]:
    print("\n== Polling missions until settled ==", flush=True)
    base = backend_url.rstrip("/")
    pending = dict(launched)
    final: dict[str, dict] = {}
    last_state: dict[str, tuple[object, object]] = {}
    deadline = time.monotonic() + timeout
    last_error: dict[str, str] = {}

    while pending:
        for label, mission_id in list(pending.items()):
            url = f"{base}/api/missions/{urllib.parse.quote(mission_id)}"
            status, raw, _, err = fetch(url, timeout=30.0)
            if err or status != 200:
                message = err or f"HTTP {status}"
                if last_error.get(mission_id) != message:
                    last_error[mission_id] = message
                    results.info(f"{label} ({mission_id}): poll error: {message}; retrying")
                continue
            last_error.pop(mission_id, None)
            body, parse_err = parse_json(raw)
            if parse_err or body is None:
                results.info(
                    f"{label} ({mission_id}): malformed JSON ({parse_err}); retrying"
                )
                continue
            state = (body.get("phase"), body.get("status"))
            if last_state.get(mission_id) != state:
                last_state[mission_id] = state
                results.info(
                    f"{label} ({mission_id}): phase={state[0]} status={state[1]}"
                )
            if is_terminal(body):
                final[label] = body
                del pending[label]

        if not pending:
            break
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        time.sleep(min(interval, remaining))

    if pending:
        for label, mission_id in pending.items():
            phase, status = last_state.get(mission_id, ("unknown", "unknown"))
            results.record(
                f"{label} settled before timeout",
                False,
                f"missionId={mission_id} still phase={phase} status={status} "
                f"after {timeout:.0f}s",
            )
    return final, pending


def verification_checks(
    label: str,
    mode: str,
    mission: dict,
    mission_id: str,
    results: Results,
) -> None:
    tasks = mission.get("tasks")
    if not isinstance(tasks, list) or not tasks:
        results.record(f"{label} tasks completed", False, "no tasks reported")
        results.record(f"{label} verification passed", False, "no tasks to verify")
        return

    task_summaries = []
    completed = True
    for task in tasks:
        if not isinstance(task, dict):
            completed = False
            continue
        task_status = str(task.get("status", "")).lower()
        if task_status != "completed":
            completed = False
        task_summaries.append(
            f"task {task.get('taskId', '?')} {task.get('kind', '?')}: "
            f"status={task.get('status')} priceAvax={task.get('priceAvax')}"
        )
    results.record(
        f"{label} tasks completed",
        completed,
        f"{len(tasks)} task(s); " + "; ".join(task_summaries),
    )

    expected_kind = "forge" if mode == "audit" else "checks"
    verification_ok = True
    details = []
    for task in tasks:
        if not isinstance(task, dict):
            verification_ok = False
            continue
        task_id = task.get("taskId", "?")
        reports = task.get("verifications")
        if not isinstance(reports, list) or not reports:
            verification_ok = False
            details.append(f"task {task_id}: no verification report")
            continue
        latest = reports[-1] if isinstance(reports[-1], dict) else {}
        report_kind = str(latest.get("kind", "")).lower()
        passed = latest.get("passed") is True
        check_results = latest.get("checks")
        checks_ok = isinstance(check_results, list) and all(
            isinstance(c, dict) and c.get("passed") is True for c in check_results
        )
        attempts = len(reports)
        latest_ok = passed and report_kind == expected_kind and checks_ok
        if not latest_ok:
            verification_ok = False
        failed_checks = [
            c.get("name", "?")
            for c in (check_results or [])
            if isinstance(c, dict) and c.get("passed") is not True
        ]
        detail = (
            f"task {task_id}: kind={latest.get('kind')} passed={latest.get('passed')} "
            f"checks={len(check_results) if isinstance(check_results, list) else 0} "
            f"attempt={latest.get('attempt')} reports={attempts}"
        )
        if failed_checks:
            detail += f" failedChecks={','.join(str(x) for x in failed_checks)}"
        notes = latest.get("notes")
        if isinstance(notes, str) and notes:
            short_notes = notes if len(notes) <= 180 else notes[:180] + "..."
            detail += f" notes={short_notes!r}"
        details.append(detail)

    name = (
        f"{label} forge verification passed"
        if mode == "audit"
        else f"{label} checks verification passed"
    )
    results.record(name, verification_ok, "; ".join(details))

    findings = mission.get("findings")
    if mode == "audit":
        if isinstance(findings, list) and findings:
            proven = sum(1 for f in findings if isinstance(f, dict) and f.get("proven") is True)
            remediated = sum(
                1 for f in findings if isinstance(f, dict) and f.get("remediated") is True
            )
            results.info(
                f"{label} ({mission_id}) findings: {len(findings)} reported, "
                f"{proven} proven, {remediated} remediated"
            )
        else:
            results.info(f"{label} ({mission_id}) findings: none reported")


def budget_checks(
    label: str,
    mission: dict,
    mission_id: str,
    requested_budget: str,
    results: Results,
) -> None:
    budget = parse_decimal(mission.get("budgetAvax"))
    expected_budget = parse_decimal(requested_budget)
    result = mission.get("result")
    if not isinstance(result, dict):
        results.record(
            f"{label} budget reconciles",
            False,
            f"missionId={mission_id} has no result object",
        )
        return
    spent = parse_decimal(result.get("spentAvax"))
    refunded = parse_decimal(result.get("refundedAvax"))
    tasks = mission.get("tasks") if isinstance(mission.get("tasks"), list) else []
    completed_prices: list[Decimal] = []
    prices_ok = True
    for task in tasks:
        if not isinstance(task, dict):
            continue
        status = str(task.get("status", "")).lower()
        if status != "completed":
            continue
        price = parse_decimal(task.get("priceAvax"))
        if price is None:
            prices_ok = False
        else:
            completed_prices.append(price)

    sum_prices = sum(completed_prices, Decimal("0"))
    values_ok = (
        budget is not None
        and expected_budget is not None
        and spent is not None
        and refunded is not None
        and prices_ok
    )
    reconciles = (
        values_ok
        and budget == expected_budget
        and spent >= 0
        and refunded >= 0
        and spent + refunded == budget
        and spent == sum_prices
    )
    if values_ok:
        detail = (
            f"requested={expected_budget} budget={budget} spent={spent} "
            f"refunded={refunded} spent+refunded={spent + refunded} "
            f"completedTaskPrices={sum_prices}"
        )
    else:
        detail = (
            f"requested={requested_budget} budget={mission.get('budgetAvax')} "
            f"spent={result.get('spentAvax')} refunded={result.get('refundedAvax')} "
            f"taskPricesOk={prices_ok}"
        )
    results.record(f"{label} budget reconciles", reconciles, detail)
    summary = result.get("summary")
    if isinstance(summary, str) and summary:
        results.info(f"{label} ({mission_id}) summary: {summary}")


def simulation_checks(
    label: str,
    mission: dict,
    mission_id: str,
    results: Results,
) -> None:
    ledger = mission.get("ledger")
    entries = ledger if isinstance(ledger, list) else []
    null_blocks = sum(
        1
        for entry in entries
        if not isinstance(entry, dict) or entry.get("blockNumber") is None
    )
    nonnull_blocks = len(entries) - null_blocks
    simulated = mission.get("simulated")
    simulated_bool = simulated is True
    ledger_all_null = null_blocks == len(entries)
    consistent = simulated_bool == ledger_all_null
    results.record(
        f"{label} simulation metadata consistent",
        consistent,
        f"simulated={simulated}, ledgerEntries={len(entries)}, "
        f"blockNumberNull={null_blocks}, blockNumberNonNull={nonnull_blocks}",
    )
    if simulated_bool and ledger_all_null:
        results.note(
            f"{label} mission {mission_id} reports simulated=true; "
            f"all {len(entries)} ledger entry/entries have blockNumber=null "
            "(no onchain transactions were broadcast)"
        )
    elif simulated_bool:
        results.note(
            f"{label} mission {mission_id} reports simulated=true but "
            f"{nonnull_blocks} ledger entries have a blockNumber"
        )
    elif ledger_all_null:
        results.note(
            f"{label} mission {mission_id} reports simulated={simulated} but "
            f"all {len(entries)} ledger entries have blockNumber=null"
        )
    else:
        results.note(
            f"{label} mission {mission_id} reports simulated=false; "
            f"{nonnull_blocks} of {len(entries)} ledger entries have a blockNumber"
        )


def verify_mission(
    label: str,
    mode: str,
    mission: dict,
    mission_id: str,
    requested_budget: str,
    results: Results,
) -> None:
    print(f"\n== Verify {label} ({mission_id}) ==", flush=True)
    phase = str(mission.get("phase", "")).lower()
    status = str(mission.get("status", "")).lower()
    settled = status == "settled" and phase in {"refunded", "completed"}
    detail = f"missionId={mission_id}, phase={phase}, status={status}"
    error = mission.get("error")
    if error:
        detail += f", error={error}"
    results.record(f"{label} settled cleanly", settled, detail)

    verification_checks(label, mode, mission, mission_id, results)
    budget_checks(label, mission, mission_id, requested_budget, results)
    simulation_checks(label, mission, mission_id, results)


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify the deployed MERCURY frontend and backend stack."
    )
    parser.add_argument(
        "--frontend-url",
        default=os.environ.get("FRONTEND_URL", DEFAULT_FRONTEND_URL),
        help=f"frontend base URL (default: {DEFAULT_FRONTEND_URL})",
    )
    parser.add_argument(
        "--backend-url",
        default=os.environ.get("BACKEND_URL", DEFAULT_BACKEND_URL),
        help=f"backend base URL (default: {DEFAULT_BACKEND_URL})",
    )
    parser.add_argument(
        "--expected-backend-url",
        default=DEFAULT_BACKEND_URL,
        help="backend URL that the built frontend JS must reference",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=float(os.environ.get("POLL_TIMEOUT", "420")),
        help="seconds to wait for both missions to settle (default: 420)",
    )
    parser.add_argument(
        "--poll-interval",
        type=float,
        default=float(os.environ.get("POLL_INTERVAL", "3")),
        help="seconds between mission polls (default: 3)",
    )
    args = parser.parse_args()

    token = os.environ.get("MERCURY_PAYMENT_TOKEN") or None
    results = Results()

    print("MERCURY live stack verification", flush=True)
    print(f"frontend: {args.frontend_url}", flush=True)
    print(f"backend:  {args.backend_url}", flush=True)

    check_frontend(args.frontend_url, args.expected_backend_url, results)
    check_backend_health(args.backend_url, results)
    check_agents(args.backend_url, results)
    check_missions_list(args.backend_url, results)

    print("\n== Launch missions ==", flush=True)
    mode_a_id = launch_mission(
        args.backend_url, "Mode A (access-control-vault)", MODE_A_PAYLOAD, token, results
    )
    mode_b_id = launch_mission(
        args.backend_url, "Mode B (autonomous mission)", MODE_B_PAYLOAD, token, results
    )

    launched: dict[str, str] = {}
    if mode_a_id:
        launched["Mode A (access-control-vault)"] = mode_a_id
    if mode_b_id:
        launched["Mode B (autonomous mission)"] = mode_b_id

    if launched:
        final, pending = poll_missions(
            args.backend_url, launched, args.timeout, args.poll_interval, results
        )
        if "Mode A (access-control-vault)" in final:
            verify_mission(
                "Mode A (access-control-vault)",
                "audit",
                final["Mode A (access-control-vault)"],
                mode_a_id or "",
                MODE_A_BUDGET_AVAX,
                results,
            )
        if "Mode B (autonomous mission)" in final:
            verify_mission(
                "Mode B (autonomous mission)",
                "mission",
                final["Mode B (autonomous mission)"],
                mode_b_id or "",
                MODE_B_BUDGET_AVAX,
                results,
            )

    print("\n== Summary ==", flush=True)
    for name, passed, detail in results.checks:
        print(f"{'PASS' if passed else 'FAIL'}  {name}" + (f"  ({detail})" if detail else ""))
    print(
        f"\nchecks: {len(results.checks)} total, {results.passed} passed, "
        f"{results.failed} failed",
        flush=True,
    )

    if results.failed == 0:
        print("\nLIVE STACK VERIFICATION: PASS", flush=True)
        return 0
    print("\nLIVE STACK VERIFICATION: FAIL", flush=True)
    return 1


if __name__ == "__main__":
    sys.exit(main())
