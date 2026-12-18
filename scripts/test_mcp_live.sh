#!/usr/bin/env bash
# MERCURY live MCP server test.
#
# Exercises the live Streamable HTTP MCP endpoint with no API key:
#   1. GET  /mcp            HTTP 200 + server capabilities JSON
#   2. initialize           valid JSON-RPC 2.0 response with serverInfo
#   3. tools/list           all 5 MERCURY tools present
#   4. tools/call           mercury_list_agents, mercury_get_contracts
#                           (all 4 Fuji addresses), mercury_get_metrics,
#                           mercury_launch_mission (Mode A
#                           access-control-vault) and mercury_get_mission
#
# Usage:
#   scripts/test_mcp_live.sh
#
# Environment:
#   MCP_URL        MCP endpoint (default: live trycloudflare tunnel)
#   HTTP_TIMEOUT   Per-request timeout in seconds (default: 30)
#
# Exit code 0: every check passed.
# Exit code 1: at least one check failed.

set -uo pipefail

MCP_URL="${MCP_URL:-https://distributors-variation-indirect-melissa.trycloudflare.com/mcp}"
HTTP_TIMEOUT="${HTTP_TIMEOUT:-30}"

PASS=0
FAIL=0

EXPECTED_TOOLS=(
  "mercury_list_agents"
  "mercury_launch_mission"
  "mercury_get_mission"
  "mercury_get_metrics"
  "mercury_get_contracts"
)

EXPECTED_CONTRACTS=(
  "0xa1db47907a7266a35ddae48f6d9d3095e75a18b6"
  "0xa40eba23edafa19122d79a25c8b655d82d3afa33"
  "0x67d216a7df3b4f05dd637ca0a484d5ae9b900e37"
  "0x6555962a703471edc170a7b4537f4bcb2907c775"
)

pass() {
  PASS=$((PASS + 1))
  printf '  PASS  %s\n' "$1"
}

fail() {
  FAIL=$((FAIL + 1))
  printf '  FAIL  %s\n' "$1"
  if [ -n "${2:-}" ]; then
    printf '        %s\n' "$2"
  fi
}

check_jq() {
  local desc="$1" file="$2" filter="$3"
  if jq -e "$filter" "$file" >/dev/null 2>&1; then
    pass "$desc"
  else
    local detail
    detail=$(jq -c . "$file" 2>/dev/null | head -c 240 || true)
    fail "$desc" "response: ${detail:-<empty or invalid JSON>}"
  fi
}

for bin in curl jq; do
  if ! command -v "$bin" >/dev/null 2>&1; then
    echo "ERROR: required command not found: $bin" >&2
    exit 1
  fi
done

TMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/mcp-live.XXXXXX")
trap 'rm -rf "$TMP_DIR"' EXIT

post_mcp() {
  local body="$1" out="$2" status
  if ! status=$(curl -sS --max-time "$HTTP_TIMEOUT" --retry 2 --retry-delay 1 \
    -o "$out" -w '%{http_code}' \
    -X POST "$MCP_URL" \
    -H 'Content-Type: application/json' \
    -H 'Accept: application/json, text/event-stream' \
    --data-binary "$body" 2>"$TMP_DIR/curl.err"); then
    status="000"
  fi
  printf '%s' "$status"
}

call_tool() {
  local name="$1" args="$2" out="$3" id="$4" status
  local payload
  payload=$(jq -nc --arg name "$name" --argjson args "$args" --argjson id "$id" \
    '{jsonrpc:"2.0",id:$id,method:"tools/call",params:{name:$name,arguments:$args}}')
  status=$(post_mcp "$payload" "$out")
  if [ "$status" != "200" ]; then
    fail "$name HTTP 200" "HTTP status ${status}; $(head -c 200 "$out" 2>/dev/null || true)"
    return 1
  fi
  pass "$name HTTP 200"

  if ! jq -e --argjson id "$id" '.jsonrpc == "2.0" and .id == $id and (.result | type == "object")' \
    "$out" >/dev/null 2>&1; then
    fail "$name valid JSON-RPC 2.0 response" "$(head -c 240 "$out" 2>/dev/null || true)"
    return 1
  fi
  pass "$name valid JSON-RPC 2.0 response"

  if ! jq -e '.result.isError == false' "$out" >/dev/null 2>&1; then
    local msg
    msg=$(jq -r '.result.content[0].text // .error.message // "isError=true"' "$out" 2>/dev/null || true)
    fail "$name returned success (isError=false)" "${msg:-isError=true}"
    return 1
  fi
  pass "$name returned success (isError=false)"

  jq -c '.result | .structuredContent // ((.content[0].text // "null") | fromjson)' \
    "$out" >"$TMP_DIR/$name.payload.json" 2>/dev/null || echo 'null' >"$TMP_DIR/$name.payload.json"
  return 0
}

echo "MERCURY live MCP test"
echo "Endpoint: $MCP_URL"
echo

# 1. GET /mcp ----------------------------------------------------------------
echo "[1/7] GET /mcp"
GET_OUT="$TMP_DIR/get.json"
if ! GET_STATUS=$(curl -sS --max-time "$HTTP_TIMEOUT" --retry 2 --retry-delay 1 \
  -o "$GET_OUT" -w '%{http_code}' "$MCP_URL" 2>"$TMP_DIR/curl.err"); then
  GET_STATUS="000"
fi
if [ "$GET_STATUS" = "200" ]; then
  pass "GET /mcp HTTP 200"
else
  fail "GET /mcp HTTP 200" "HTTP status ${GET_STATUS}; $(head -c 200 "$TMP_DIR/curl.err" 2>/dev/null || true)"
fi
check_jq "GET /mcp returns capabilities JSON with serverInfo" "$GET_OUT" \
  '.ok == true and (.serverInfo.name | type == "string") and (.capabilities | type == "object")'

# 2. POST initialize ---------------------------------------------------------
echo "[2/7] POST initialize"
INIT_OUT="$TMP_DIR/initialize.json"
INIT_BODY='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test_mcp_live.sh","version":"1.0.0"}}}'
if [ "$(post_mcp "$INIT_BODY" "$INIT_OUT")" = "200" ]; then
  pass "POST initialize HTTP 200"
else
  fail "POST initialize HTTP 200" "response: $(head -c 240 "$INIT_OUT" 2>/dev/null || true)"
fi
check_jq "initialize is valid JSON-RPC 2.0 with matching id" "$INIT_OUT" \
  '.jsonrpc == "2.0" and .id == 1 and (.error == null) and (.result | type == "object")'
check_jq "initialize result includes serverInfo and protocolVersion" "$INIT_OUT" \
  '.result.serverInfo.name == "mercury-avax" and (.result.serverInfo.version | type == "string") and (.result.protocolVersion | type == "string") and (.result.capabilities.tools | type == "object")'

# 3. POST tools/list ---------------------------------------------------------
echo "[3/7] POST tools/list"
LIST_OUT="$TMP_DIR/tools-list.json"
LIST_BODY='{"jsonrpc":"2.0","id":2,"method":"tools/list"}'
if [ "$(post_mcp "$LIST_BODY" "$LIST_OUT")" = "200" ]; then
  pass "POST tools/list HTTP 200"
else
  fail "POST tools/list HTTP 200" "response: $(head -c 240 "$LIST_OUT" 2>/dev/null || true)"
fi
check_jq "tools/list is valid JSON-RPC 2.0" "$LIST_OUT" \
  '.jsonrpc == "2.0" and .id == 2 and (.error == null) and (.result.tools | type == "array")'
for tool in "${EXPECTED_TOOLS[@]}"; do
  if jq -e --arg tool "$tool" '.result.tools | map(.name) | index($tool) != null' \
    "$LIST_OUT" >/dev/null 2>&1; then
    pass "tools/list includes $tool"
  else
    fail "tools/list includes $tool"
  fi
done

# 4. tools/call mercury_list_agents -----------------------------------------
echo "[4/7] mercury_list_agents"
if call_tool "mercury_list_agents" '{}' "$TMP_DIR/list_agents.json" 3; then
  PAYLOAD="$TMP_DIR/mercury_list_agents.payload.json"
  if jq -e '(.agents | type == "array") and (.agents | length) >= 3' "$PAYLOAD" >/dev/null 2>&1; then
    pass "mercury_list_agents returns 3 specialist agents"
  else
    fail "mercury_list_agents returns 3 specialist agents" "payload: $(head -c 240 "$PAYLOAD")"
  fi
fi

# 5. tools/call mercury_get_contracts ---------------------------------------
echo "[5/7] mercury_get_contracts"
if call_tool "mercury_get_contracts" '{}' "$TMP_DIR/get_contracts.json" 4; then
  PAYLOAD="$TMP_DIR/mercury_get_contracts.payload.json"
  if jq -e '.chainId == 43113 and (.contracts | type == "array") and (.contracts | length) == 4' \
    "$PAYLOAD" >/dev/null 2>&1; then
    pass "mercury_get_contracts reports Fuji chainId 43113 with 4 contracts"
  else
    fail "mercury_get_contracts reports Fuji chainId 43113 with 4 contracts" \
      "payload: $(head -c 240 "$PAYLOAD")"
  fi
  for addr in "${EXPECTED_CONTRACTS[@]}"; do
    if jq -e --arg addr "$addr" \
      '[.contracts[].address | ascii_downcase] | index($addr) != null' "$PAYLOAD" \
      >/dev/null 2>&1; then
      pass "mercury_get_contracts includes Fuji address $addr"
    else
      fail "mercury_get_contracts includes Fuji address $addr"
    fi
  done
fi

# 6. tools/call mercury_get_metrics -----------------------------------------
echo "[6/7] mercury_get_metrics"
if call_tool "mercury_get_metrics" '{}' "$TMP_DIR/get_metrics.json" 5; then
  PAYLOAD="$TMP_DIR/mercury_get_metrics.payload.json"
  if jq -e '
    (.total_missions | type == "number")
    and (.active_agents == 3)
    and (.chain_id == 43113)
    and (.total_escrow_avax | type == "string")
    and (.forge_available | type == "boolean")
  ' "$PAYLOAD" >/dev/null 2>&1; then
    pass "mercury_get_metrics returns protocol metrics schema"
  else
    fail "mercury_get_metrics returns protocol metrics schema" \
      "payload: $(head -c 240 "$PAYLOAD")"
  fi
fi

# 7. Mode A launch + get_mission --------------------------------------------
echo "[7/7] mercury_launch_mission (Mode A access-control-vault) + mercury_get_mission"
if call_tool "mercury_launch_mission" \
  '{"mode":"audit","target_id":"access-control-vault"}' \
  "$TMP_DIR/launch_mission.json" 6; then
  PAYLOAD="$TMP_DIR/mercury_launch_mission.payload.json"
  MISSION_ID=$(jq -r '.mission_id // empty' "$PAYLOAD" 2>/dev/null || true)
  if [ -n "$MISSION_ID" ]; then
    pass "mercury_launch_mission returned mission_id ($MISSION_ID)"
  else
    fail "mercury_launch_mission returned mission_id" "payload: $(head -c 240 "$PAYLOAD")"
  fi
  if jq -e '.mode == "audit" and .target_id == "access-control-vault" and .status == "accepted"' \
    "$PAYLOAD" >/dev/null 2>&1; then
    pass "mercury_launch_mission accepted Mode A access-control-vault"
  else
    fail "mercury_launch_mission accepted Mode A access-control-vault" \
      "payload: $(head -c 240 "$PAYLOAD")"
  fi

  if [ -n "$MISSION_ID" ]; then
    if call_tool "mercury_get_mission" \
      "$(jq -nc --arg id "$MISSION_ID" '{mission_id:$id}')" \
      "$TMP_DIR/get_mission.json" 7; then
      PAYLOAD="$TMP_DIR/mercury_get_mission.payload.json"
      if jq -e --arg id "$MISSION_ID" \
        '.id == $id and (.status | type == "string") and (.status | length > 0)' \
        "$PAYLOAD" >/dev/null 2>&1; then
        pass "mercury_get_mission returns the launched mission"
      else
        fail "mercury_get_mission returns the launched mission" \
          "payload: $(head -c 240 "$PAYLOAD")"
      fi
    fi
  else
    fail "mercury_get_mission returns the launched mission" "no mission_id to query"
  fi
fi

echo
TOTAL=$((PASS + FAIL))
echo "Summary: ${PASS}/${TOTAL} checks passed, ${FAIL} failed"

if [ "$FAIL" -ne 0 ]; then
  exit 1
fi
exit 0
