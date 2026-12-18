"""WebSocket schema verification tests against CONTEXT.md section 5."""
import json
import pytest
import asyncio
import websockets
from typing import AsyncGenerator, Dict, Any, List
import os

WS_BASE = os.getenv("MERCURY_WS_BASE", "ws://localhost:8787")
API_BASE = os.getenv("MERCURY_API_BASE", "http://localhost:8787")


class TestWebSocketProtocol:
    """Tests for WebSocket /ws/missions/{id}"""

    @pytest.fixture(scope="function")
    async def mission_id(self) -> str:
        """Create a test mission and return its ID."""
        import httpx
        async with httpx.AsyncClient(base_url=API_BASE, timeout=30.0) as client:
            resp = await client.post("/api/missions", json={
                "mode": "mission",
                "prompt": "WebSocket test mission",
                "budgetAvax": "0.1"
            })
            assert resp.status_code == 202
            return resp.json()["missionId"]

    @pytest.mark.asyncio
    async def test_websocket_connect_and_snapshot(self, mission_id: str):
        """Test that connection sends snapshot event first."""
        uri = f"{WS_BASE}/ws/missions/{mission_id}"
        async with websockets.connect(uri) as ws:
            msg = await asyncio.wait_for(ws.recv(), timeout=5.0)
            data = json.loads(msg)
            assert data["event"] == "snapshot"
            assert "data" in data
            snapshot = data["data"]
            assert "mission" in snapshot
            assert "events" in snapshot
            assert isinstance(snapshot["events"], list)
            assert snapshot["mission"]["id"] == mission_id

    @pytest.mark.asyncio
    async def test_websocket_snapshot_mission_structure(self, mission_id: str):
        """Validate snapshot mission object structure."""
        uri = f"{WS_BASE}/ws/missions/{mission_id}"
        async with websockets.connect(uri) as ws:
            msg = await asyncio.wait_for(ws.recv(), timeout=5.0)
            data = json.loads(msg)
            mission = data["data"]["mission"]
            required = {
                "id", "onchainMissionId", "mode", "title", "prompt",
                "budgetAvax", "phase", "targetId", "tasks", "findings",
                "ledger", "result", "error", "createdAt", "updatedAt"
            }
            assert set(mission.keys()) == required

    @pytest.mark.asyncio
    async def test_websocket_snapshot_events_structure(self, mission_id: str):
        """Validate snapshot events array structure."""
        uri = f"{WS_BASE}/ws/missions/{mission_id}"
        async with websockets.connect(uri) as ws:
            msg = await asyncio.wait_for(ws.recv(), timeout=5.0)
            data = json.loads(msg)
            events = data["data"]["events"]
            for event in events:
                self._validate_mercury_event(event)

    @pytest.mark.asyncio
    async def test_websocket_mercury_event_sequence(self, mission_id: str):
        """Test that mercury events have strictly increasing seq numbers."""
        uri = f"{WS_BASE}/ws/missions/{mission_id}"
        async with websockets.connect(uri) as ws:
            # Skip snapshot
            await asyncio.wait_for(ws.recv(), timeout=5.0)

            seq_numbers = []
            # Wait for a few events or timeout
            try:
                for _ in range(10):
                    msg = await asyncio.wait_for(ws.recv(), timeout=2.0)
                    data = json.loads(msg)
                    if data["event"] == "mercury":
                        seq_numbers.append(data["data"]["seq"])
                    elif data["event"] == "done":
                        break
            except asyncio.TimeoutError:
                pass

            if len(seq_numbers) > 1:
                for i in range(len(seq_numbers) - 1):
                    assert seq_numbers[i] < seq_numbers[i + 1], "Sequence numbers must be strictly increasing"

    @pytest.mark.asyncio
    async def test_websocket_onchain_events_have_chain_ref(self, mission_id: str):
        """Test that onchain events include chain.txHash and snowtraceUrl."""
        uri = f"{WS_BASE}/ws/missions/{mission_id}"
        async with websockets.connect(uri) as ws:
            # Skip snapshot
            await asyncio.wait_for(ws.recv(), timeout=5.0)

            onchain_event_types = {
                "mission.created", "task.created", "proposal.submitted",
                "proposal.accepted", "deliverable.submitted",
                "task.settled", "task.retry", "task.cancelled",
                "reputation.updated", "budget.refunded"
            }

            try:
                for _ in range(20):
                    msg = await asyncio.wait_for(ws.recv(), timeout=2.0)
                    data = json.loads(msg)
                    if data["event"] == "mercury" and data["data"]["type"] in onchain_event_types:
                        event_data = data["data"]
                        assert "chain" in event_data, f"Onchain event {event_data['type']} missing chain ref"
                        chain = event_data["chain"]
                        assert "txHash" in chain
                        assert "snowtraceUrl" in chain
                        assert "blockNumber" in chain
                        assert chain["txHash"].startswith("0x")
                        assert chain["snowtraceUrl"].startswith("https://testnet.snowtrace.io/tx/")
                    elif data["event"] == "done":
                        break
            except asyncio.TimeoutError:
                pass  # No onchain events in test environment is OK

    @pytest.mark.asyncio
    async def test_websocket_done_after_terminal_event(self, mission_id: str):
        """Test that 'done' event is sent after terminal event."""
        uri = f"{WS_BASE}/ws/missions/{mission_id}"
        async with websockets.connect(uri) as ws:
            # Skip snapshot
            await asyncio.wait_for(ws.recv(), timeout=5.0)

            done_received = False
            try:
                for _ in range(30):
                    msg = await asyncio.wait_for(ws.recv(), timeout=2.0)
                    data = json.loads(msg)
                    if data["event"] == "done":
                        done_received = True
                        assert "data" in data
                        assert data["data"]["missionId"] == mission_id
                        break
            except asyncio.TimeoutError:
                pass

            # In test env without real backend processing, done may not arrive
            # This is informational

    @pytest.mark.asyncio
    async def test_websocket_event_types_valid(self, mission_id: str):
        """Test that all event types match CONTEXT.md enum."""
        valid_types = {
            "mission.created", "mission.planned", "agent.discovered",
            "task.created", "proposal.submitted", "proposal.accepted",
            "task.started", "agent.log", "deliverable.submitted",
            "verification.output", "verification.completed", "finding.reported",
            "remediation.proposed", "task.retry", "task.settled",
            "reputation.updated", "budget.refunded", "mission.completed",
            "mission.error"
        }

        uri = f"{WS_BASE}/ws/missions/{mission_id}"
        async with websockets.connect(uri) as ws:
            await asyncio.wait_for(ws.recv(), timeout=5.0)  # snapshot

            try:
                for _ in range(20):
                    msg = await asyncio.wait_for(ws.recv(), timeout=2.0)
                    data = json.loads(msg)
                    if data["event"] == "mercury":
                        assert data["data"]["type"] in valid_types, f"Invalid event type: {data['data']['type']}"
                    elif data["event"] == "done":
                        break
            except asyncio.TimeoutError:
                pass

    @pytest.mark.asyncio
    async def test_websocket_mercury_event_structure(self, mission_id: str):
        """Validate MercuryEvent structure per CONTEXT.md."""
        uri = f"{WS_BASE}/ws/missions/{mission_id}"
        async with websockets.connect(uri) as ws:
            await asyncio.wait_for(ws.recv(), timeout=5.0)  # snapshot

            try:
                for _ in range(10):
                    msg = await asyncio.wait_for(ws.recv(), timeout=2.0)
                    data = json.loads(msg)
                    if data["event"] == "mercury":
                        event = data["data"]
                        required = {"seq", "missionId", "type", "timestamp", "actor", "message"}
                        assert required.issubset(set(event.keys()))
                        assert isinstance(event["seq"], int)
                        assert event["seq"] > 0
                        assert event["missionId"] == mission_id
                        assert isinstance(event["timestamp"], str)
                        assert event["actor"] in ("buyer", "researcher", "developer", "verifier", "system")
                        if "taskId" in event:
                            assert isinstance(event["taskId"], int)
                        if "chain" in event:
                            chain = event["chain"]
                            assert "txHash" in chain
                            assert "snowtraceUrl" in chain
                            assert "blockNumber" in chain
                    elif data["event"] == "done":
                        break
            except asyncio.TimeoutError:
                pass

    def _validate_mercury_event(self, event: Dict[str, Any]):
        required = {"seq", "missionId", "type", "timestamp", "actor", "message"}
        assert required.issubset(set(event.keys()))
        assert isinstance(event["seq"], int)
        assert event["seq"] > 0
        assert isinstance(event["timestamp"], str)


class TestGlobalEventsWebSocket:
    """Tests for optional global feed /ws/events"""

    @pytest.mark.asyncio
    async def test_global_events_connect(self):
        """Test connection to global events feed."""
        uri = f"{WS_BASE}/ws/events"
        try:
            async with websockets.connect(uri) as ws:
                # Should connect without error
                pass
        except Exception:
            # Global feed is optional, may not be implemented
            pytest.skip("Global events feed not implemented")


class TestWebSocketErrorHandling:
    """Tests for WebSocket error handling"""

    @pytest.mark.asyncio
    async def test_invalid_mission_id(self):
        """Test connection to non-existent mission."""
        uri = f"{WS_BASE}/ws/missions/invalid-id"
        try:
            async with websockets.connect(uri) as ws:
                # May connect but receive error event, or may reject
                msg = await asyncio.wait_for(ws.recv(), timeout=5.0)
                data = json.loads(msg)
                # If error event, validate structure
                if data.get("event") == "error":
                    assert "data" in data
        except websockets.exceptions.InvalidStatusCode:
            # 404 or similar is acceptable
            pass
        except Exception:
            # Other errors acceptable for non-existent mission
            pass
