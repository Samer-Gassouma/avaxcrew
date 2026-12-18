# MERCURY Live Stack Verification Report

- **Date (UTC):** 2026-12-18
- **Frontend:** https://nuclear-joke-footwear-optimum.trycloudflare.com
- **Backend:** https://nuclear-joke-footwear-optimum.trycloudflare.com
- **Script:** `scripts/verify_live_stack.py` (Python standard library only)
- **Command:** `python3 scripts/verify_live_stack.py`
- **Result:** **PASS** — 24/24 checks passed, 0 failed

## Stack checks

| # | Check | Result | Details |
| --- | --- | --- | --- |
| 1 | Frontend responds HTTP 200 | PASS | HTTP 200 |
| 2 | Frontend built JS references expected backend | PASS | Found in `page-b0c58199a1663d5a.js` (7 JS chunks inspected) |
| 3 | All frontend JS chunks load HTTP 200 | PASS | 7/7 chunks loaded |
| 4 | Backend `/health` responds HTTP 200 | PASS | HTTP 200 |
| 5 | Backend `/health` returns JSON | PASS | — |
| 6 | Backend `/health` ok=true and chain_id=43113 | PASS | ok=True, chain_id=43113 |
| 7 | Backend `/health` contracts_configured=true | PASS | contracts_configured=True, blockNumber=62885130, forgeAvailable=True, rpc_mode=sim |
| 8 | `GET /api/agents` responds HTTP 200 | PASS | HTTP 200 |
| 9 | `GET /api/agents` returns agents array | PASS | 3 agents: researcher, developer, verifier |
| 10 | `GET /api/agents` roster is non-empty | PASS | 3 agents |
| 11 | `GET /api/missions` responds HTTP 200 | PASS | HTTP 200 |
| 12 | `GET /api/missions` returns missions array | PASS | 0 missions present before launch |
| 13 | `POST /api/missions` Mode A accepted | PASS | HTTP 202, missionId=m_01, wsUrl=/ws |
| 14 | `POST /api/missions` Mode B accepted | PASS | HTTP 202, missionId=m_02, wsUrl=/ws |
| 15 | Mode A settled cleanly | PASS | missionId=m_01, phase=refunded, status=settled |
| 16 | Mode A tasks completed | PASS | 2/2 tasks `Completed` |
| 17 | Mode A forge verification passed | PASS | Both tasks verified with `kind=forge`, `passed=True` |
| 18 | Mode A budget reconciles | PASS | 0.203890984911933824 + 0.296109015088066176 = 0.5 AVAX |
| 19 | Mode A simulation metadata consistent | PASS | simulated=True, 14/14 ledger entries `blockNumber=null` |
| 20 | Mode B settled cleanly | PASS | missionId=m_02, phase=refunded, status=settled |
| 21 | Mode B tasks completed | PASS | 2/2 tasks `Completed` |
| 22 | Mode B checks verification passed | PASS | Both tasks verified with `kind=checks`, `passed=True` |
| 23 | Mode B budget reconciles | PASS | 0.203329573795516608 + 0.196670426204483392 = 0.4 AVAX |
| 24 | Mode B simulation metadata consistent | PASS | simulated=True, 14/14 ledger entries `blockNumber=null` |

## Mission results

| Field | Mode A — `access-control-vault` | Mode B — autonomous mission |
| --- | --- | --- |
| Mission ID | `m_01` | `m_02` |
| Mode | `audit` | `mission` |
| Phase / status | `refunded` / `settled` | `refunded` / `settled` |
| Budget | 0.5 AVAX | 0.4 AVAX |
| Spent | 0.203890984911933824 AVAX | 0.203329573795516608 AVAX |
| Refunded | 0.296109015088066176 AVAX | 0.196670426204483392 AVAX |
| Spent + refunded | 0.500000000000000000 AVAX | 0.400000000000000000 AVAX |
| Completed task prices | 0.203890984911933824 AVAX | 0.203329573795516608 AVAX |
| Ledger entries (`blockNumber=null`) | 14 / 14 | 14 / 14 |

### Mode A tasks

- Task 1 (`audit`): status `Completed`, price 0.109587230438003568 AVAX, verification `kind=forge`, `passed=True`, 2/2 checks passed. Notes: original invariant fails (finding proven).
- Task 2 (`remediate`): status `Completed`, price 0.094303754473930256 AVAX, verification `kind=forge`, `passed=True`, 6/6 checks passed. Patched run: 4 pass, 0 fail, 0 skipped.
- Findings: 1 reported, 1 proven, 1 remediated.

### Mode B tasks

- Task 3 (`research`): status `Completed`, price 0.12 AVAX, verification `kind=checks`, `passed=True`, 4/4 checks passed.
- Task 4 (`develop`): status `Completed`, price 0.083329573795516608 AVAX, verification `kind=checks`, `passed=True`, 15/15 checks passed.

## Budget reconciliation

For both missions:

- `spentAvax + refundedAvax == budgetAvax` exactly (decimal arithmetic).
- `spentAvax == sum(priceAvax of completed tasks)`.
- No negative or out-of-budget amounts were reported.

## Simulation disclosure

Both missions report `simulated=true`, and every ledger entry has `blockNumber=null`
(Mode A: 14/14 entries; Mode B: 14/14 entries; 0 non-null block numbers). The backend
`/health` response also reports `rpc_mode=sim`. Therefore these missions settled against
the backend's simulated ledger and **no on-chain Fuji transactions were broadcast**.
The simulated flag is consistent with the null ledger block numbers. This report verifies
the deployed stack, mission lifecycle, forge/check verification results, and budget
accounting in simulated mode; it is not evidence of live Fuji settlement.
