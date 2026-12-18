"""Backend REST API schema verification tests against CONTEXT.md section 5."""
import json
import pytest
import httpx
from typing import Any, Dict, List


class TestHealthEndpoint:
    """Tests for GET /api/health"""

    @pytest.mark.asyncio
    async def test_health_returns_ok(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/health")
        assert resp.status_code == 200
        data = resp.json()
        assert data["ok"] is True
        assert "service" in data
        assert data["chainId"] == 43113
        assert "contractAddress" in data
        assert "uptimeSeconds" in data
        assert isinstance(data["uptimeSeconds"], int)

    @pytest.mark.asyncio
    async def test_health_response_shape(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/health")
        data = resp.json()
        required_keys = {"ok", "service", "chainId", "contractAddress", "uptimeSeconds"}
        assert set(data.keys()) == required_keys


class TestStatusEndpoint:
    """Tests for GET /api/status"""

    @pytest.mark.asyncio
    async def test_status_returns_200(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/status")
        assert resp.status_code == 200

    @pytest.mark.asyncio
    async def test_status_response_shape(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/status")
        data = resp.json()
        required_keys = {
            "ok", "chainId", "network", "rpcUrl", "registryAddress",
            "escrowAddress", "escrowBalanceAvax", "contractsDeployed",
            "forgeAvailable", "llmProvider", "agents"
        }
        assert set(data.keys()) == required_keys
        assert data["chainId"] == 43113
        assert data["network"] == "avalanche-fuji"
        assert isinstance(data["agents"], list)

    @pytest.mark.asyncio
    async def test_status_agents_array(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/status")
        data = resp.json()
        for agent in data["agents"]:
            self._validate_agent_info(agent)

    def _validate_agent_info(self, agent: Dict[str, Any]):
        required = {
            "address", "name", "role", "capabilities", "basePriceAvax",
            "endpoint", "stakeAvax", "completedJobs", "failedJobs",
            "reputationScore", "totalEarnedAvax", "active", "balanceAvax", "snowtraceUrl"
        }
        assert set(agent.keys()) == required
        assert isinstance(agent["reputationScore"], int)
        assert 0 <= agent["reputationScore"] <= 1000
        assert isinstance(agent["completedJobs"], int)
        assert isinstance(agent["failedJobs"], int)
        assert agent["active"] in (True, False)
        assert agent["snowtraceUrl"].startswith("https://testnet.snowtrace.io/address/")


class TestAgentsEndpoint:
    """Tests for GET /api/agents"""

    @pytest.mark.asyncio
    async def test_agents_returns_200(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/agents")
        assert resp.status_code == 200

    @pytest.mark.asyncio
    async def test_agents_response_shape(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/agents")
        data = resp.json()
        assert "agents" in data
        assert isinstance(data["agents"], list)

    @pytest.mark.asyncio
    async def test_agents_sorted_by_reputation_desc(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/agents")
        data = resp.json()
        agents = data["agents"]
        if len(agents) > 1:
            for i in range(len(agents) - 1):
                assert agents[i]["reputationScore"] >= agents[i + 1]["reputationScore"]

    @pytest.mark.asyncio
    async def test_agent_fields(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/agents")
        data = resp.json()
        for agent in data["agents"]:
            self._validate_agent_info(agent)

    def _validate_agent_info(self, agent: Dict[str, Any]):
        required = {
            "address", "name", "role", "capabilities", "basePriceAvax",
            "endpoint", "stakeAvax", "completedJobs", "failedJobs",
            "reputationScore", "totalEarnedAvax", "active", "balanceAvax", "snowtraceUrl"
        }
        assert set(agent.keys()) == required


class TestPresetsEndpoint:
    """Tests for GET /api/presets"""

    @pytest.mark.asyncio
    async def test_presets_returns_200(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/presets")
        assert resp.status_code == 200

    @pytest.mark.asyncio
    async def test_presets_response_shape(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/presets")
        data = resp.json()
        assert "targets" in data
        assert "missions" in data
        assert isinstance(data["targets"], list)
        assert isinstance(data["missions"], list)

    @pytest.mark.asyncio
    async def test_preset_target_fields(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/presets")
        data = resp.json()
        for target in data["targets"]:
            required = {"id", "name", "contractName", "file", "knownIssue", "invariant", "source"}
            assert set(target.keys()) == required

    @pytest.mark.asyncio
    async def test_mission_preset_fields(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/presets")
        data = resp.json()
        for preset in data["missions"]:
            required = {"id", "mode", "title", "prompt", "budgetAvax"}
            assert required.issubset(set(preset.keys()))
            assert preset["mode"] in ("audit", "mission")


class TestMissionsEndpoints:
    """Tests for /api/missions endpoints"""

    @pytest.mark.asyncio
    async def test_list_missions_returns_200(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/missions")
        assert resp.status_code == 200

    @pytest.mark.asyncio
    async def test_list_missions_response_shape(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/missions")
        data = resp.json()
        assert "missions" in data
        assert isinstance(data["missions"], list)

    @pytest.mark.asyncio
    async def test_mission_object_shape(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/missions")
        data = resp.json()
        for mission in data["missions"]:
            self._validate_mission(mission)

    def _validate_mission(self, mission: Dict[str, Any]):
        required = {
            "id", "onchainMissionId", "mode", "title", "prompt",
            "budgetAvax", "phase", "targetId", "tasks", "findings",
            "ledger", "result", "error", "createdAt", "updatedAt"
        }
        assert set(mission.keys()) == required
        assert mission["mode"] in ("audit", "mission")
        assert mission["phase"] in (
            "created", "planning", "bidding", "executing", "verifying",
            "remediating", "settling", "completed", "refunded", "error"
        )
        assert isinstance(mission["tasks"], list)
        assert isinstance(mission["findings"], list)
        assert isinstance(mission["ledger"], list)

    @pytest.mark.asyncio
    async def test_create_mission_returns_202(self, http_client: httpx.AsyncClient):
        payload = {
            "mode": "mission",
            "prompt": "Test mission for QA",
            "budgetAvax": "0.1",
            "maxRetries": 1
        }
        resp = await http_client.post("/api/missions", json=payload)
        assert resp.status_code == 202
        data = resp.json()
        assert "missionId" in data
        assert "wsUrl" in data
        assert data["wsUrl"].startswith("/ws/missions/")

    @pytest.mark.asyncio
    async def test_create_mission_validates_mode(self, http_client: httpx.AsyncClient):
        payload = {
            "mode": "invalid",
            "prompt": "Test",
            "budgetAvax": "0.1"
        }
        resp = await http_client.post("/api/missions", json=payload)
        assert resp.status_code in (400, 422)

    @pytest.mark.asyncio
    async def test_create_mission_validates_budget(self, http_client: httpx.AsyncClient):
        payload = {
            "mode": "mission",
            "prompt": "Test",
            "budgetAvax": "-1"
        }
        resp = await http_client.post("/api/missions", json=payload)
        assert resp.status_code in (400, 422)

    @pytest.mark.asyncio
    async def test_get_mission_by_id(self, http_client: httpx.AsyncClient):
        # First create a mission
        create_resp = await http_client.post("/api/missions", json={
            "mode": "mission",
            "prompt": "Test mission for GET",
            "budgetAvax": "0.1"
        })
        assert create_resp.status_code == 202
        mission_id = create_resp.json()["missionId"]

        # Then fetch it
        resp = await http_client.get(f"/api/missions/{mission_id}")
        assert resp.status_code == 200
        mission = resp.json()
        assert mission["id"] == mission_id
        self._validate_mission(mission)

    @pytest.mark.asyncio
    async def test_get_mission_not_found(self, http_client: httpx.AsyncClient):
        resp = await http_client.get("/api/missions/nonexistent")
        assert resp.status_code == 404

    @pytest.mark.asyncio
    async def test_mission_events_endpoint(self, http_client: httpx.AsyncClient):
        create_resp = await http_client.post("/api/missions", json={
            "mode": "mission",
            "prompt": "Test events",
            "budgetAvax": "0.1"
        })
        mission_id = create_resp.json()["missionId"]

        resp = await http_client.get(f"/api/missions/{mission_id}/events")
        assert resp.status_code == 200
        data = resp.json()
        assert "events" in data
        assert isinstance(data["events"], list)

    @pytest.mark.asyncio
    async def test_mission_deliverables_endpoint(self, http_client: httpx.AsyncClient):
        create_resp = await http_client.post("/api/missions", json={
            "mode": "mission",
            "prompt": "Test deliverables",
            "budgetAvax": "0.1"
        })
        mission_id = create_resp.json()["missionId"]

        resp = await http_client.get(f"/api/missions/{mission_id}/deliverables")
        assert resp.status_code == 200
        data = resp.json()
        assert "deliverables" in data
        assert isinstance(data["deliverables"], list)

    @pytest.mark.asyncio
    async def test_mission_ledger_endpoint(self, http_client: httpx.AsyncClient):
        create_resp = await http_client.post("/api/missions", json={
            "mode": "mission",
            "prompt": "Test ledger",
            "budgetAvax": "0.1"
        })
        mission_id = create_resp.json()["missionId"]

        resp = await http_client.get(f"/api/missions/{mission_id}/ledger")
        assert resp.status_code == 200
        data = resp.json()
        assert "ledger" in data
        assert isinstance(data["ledger"], list)
        for entry in data["ledger"]:
            self._validate_ledger_entry(entry)

    def _validate_ledger_entry(self, entry: Dict[str, Any]):
        required = {
            "step", "txHash", "snowtraceUrl", "blockNumber",
            "from", "to", "valueAvax", "timestamp"
        }
        assert set(entry.keys()) == required
        assert entry["snowtraceUrl"].startswith("https://testnet.snowtrace.io/tx/")


class TestVerifyForgeEndpoint:
    """Tests for POST /api/verify/forge"""

    @pytest.mark.asyncio
    async def test_verify_forge_returns_200(self, http_client: httpx.AsyncClient):
        payload = {
            "source": "// SPDX-License-Identifier: MIT\npragma solidity ^0.8.24;\ncontract Test { function test() public pure returns (bool) { return true; } }",
            "test": "// SPDX-License-Identifier: MIT\npragma solidity ^0.8.24;\nimport {Test} from \"forge-std/Test.sol\";\ncontract InvariantTest is Test { function testInvariant() public { assert(true); } }"
        }
        resp = await http_client.post("/api/verify/forge", json=payload)
        # May return 200, 501 (not implemented), or 503 (forge not available)
        assert resp.status_code in (200, 501, 503)

    @pytest.mark.asyncio
    async def test_verify_forge_response_shape(self, http_client: httpx.AsyncClient):
        payload = {
            "source": "contract Test {}",
            "test": "contract InvariantTest { function testInvariant() public { assert(true); } }"
        }
        resp = await http_client.post("/api/verify/forge", json=payload)
        if resp.status_code == 200:
            data = resp.json()
            required = {
                "taskId", "passed", "kind", "command", "exitCode",
                "output", "checks", "verificationHash", "notes", "attempt"
            }
            assert set(data.keys()) == required
            assert data["kind"] in ("forge", "checks")
            assert isinstance(data["checks"], list)


class TestErrorFormat:
    """Tests for error response format per CONTEXT.md"""

    @pytest.mark.asyncio
    async def test_error_format(self, http_client: httpx.AsyncClient):
        resp = await http_client.post("/api/missions", json={"invalid": "payload"})
        if resp.status_code >= 400:
            data = resp.json()
            assert "error" in data
            assert "code" in data["error"]
            assert "message" in data["error"]


class TestCORS:
    """Tests for CORS headers"""

    @pytest.mark.asyncio
    async def test_cors_headers(self, http_client: httpx.AsyncClient):
        resp = await http_client.options("/api/health", headers={"Origin": "http://localhost:3000"})
        # Should allow localhost:3000
        assert resp.status_code in (200, 204)
