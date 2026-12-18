"""Pytest configuration and fixtures for MERCURY backend API tests."""
import os
import pytest
import httpx
import asyncio
from typing import AsyncGenerator


BASE_URL = os.getenv("MERCURY_API_BASE", "http://localhost:8787")
WS_BASE_URL = os.getenv("MERCURY_WS_BASE", "ws://localhost:8787")


@pytest.fixture(scope="session")
def api_base() -> str:
    return BASE_URL


@pytest.fixture(scope="session")
def ws_base() -> str:
    return WS_BASE_URL


@pytest.fixture(scope="session")
async def http_client() -> AsyncGenerator[httpx.AsyncClient, None]:
    async with httpx.AsyncClient(base_url=BASE_URL, timeout=30.0) as client:
        yield client


@pytest.fixture(scope="session")
def event_loop():
    loop = asyncio.get_event_loop_policy().new_event_loop()
    yield loop
    loop.close()
