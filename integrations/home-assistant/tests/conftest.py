"""Run the real HA config and entity platforms against synthetic HTTP replies."""

from collections import defaultdict, deque
from uuid import uuid4

import pytest
from homeassistant.config_entries import SOURCE_USER, ConfigEntryState
from homeassistant.helpers import entity_registry as er
from pytest_homeassistant_custom_component.test_util.aiohttp import (
    AiohttpClientMockResponse,
)

from custom_components.bubsie.const import DOMAIN

WEB = "https://family.example.test:8443"
API = "https://api.example.test/graphql"
USER = str(uuid4())
BABY = str(uuid4())
SIBLING = str(uuid4())
START = "2026-01-02T12:00:00.123Z"
APPROVAL = {
    "status": "approved",
    "user": {"id": USER},
    "token": "station-secret",
    "refreshToken": "rotation-secret",
}


def device(hass, name="fern"):
    return er.async_get(hass).async_get(f"sensor.bubsie_{name}_last_diaper").device_id


def care(**updates):
    return {
        "recentEvents": [],
        "sleep": None,
        "pump": None,
        "feed": None,
        "diaper": None,
        **updates,
    }


def timer(kind="sleep", baby=BABY, **updates):
    return {
        "id": str(uuid4()),
        "babyId": baby,
        "type": kind,
        "version": 3,
        "startedAt": START,
        "endedAt": None,
        **updates,
    }


def error(code):
    return {
        "errors": [{"message": "private-server-detail", "extensions": {"code": code}}]
    }


class Server:
    def __init__(self, http):
        self.http = http
        self.children = {BABY: "Fern", SIBLING: "Oak"}
        self.care = defaultdict(care)
        self.replies = defaultdict(deque)
        self.calls = defaultdict(list)
        http.get(f"{WEB}/.well-known/config", json={"apiUrl": API})
        http.post(API, side_effect=self.respond)

    async def respond(self, method, url, request):
        name = request["query"].split()[1].split("(")[0]
        variables = request["variables"]
        self.calls[name].append(variables)
        status = 200
        if self.replies[name]:
            body = self.replies[name].popleft()
            if isinstance(body, int):
                status, body = body, {}
        elif name == "Pair":
            body = {"data": {"requestDeviceCode": {"code": "ABCD8234"}}}
        elif name == "Poll":
            body = {"data": {"pollDeviceCode": APPROVAL}}
        elif name == "Family":
            body = {
                "data": {
                    "me": {"id": USER},
                    "myBabies": [
                        {"id": baby_id, "name": name}
                        for baby_id, name in self.children.items()
                    ],
                }
            }
        elif name == "Care":
            body = {"data": self.care[variables["babyId"]]}
        elif name == "Log":
            body = {
                "data": {
                    "logEvent": {k: variables[k] for k in ("id", "babyId", "type")}
                }
            }
        elif name == "Finish":
            event = next(
                event
                for child in self.care.values()
                for event in child["recentEvents"]
                if event["id"] == variables["id"]
            )
            event["endedAt"] = variables["end"]
            body = {
                "data": {"updateEvent": {k: event[k] for k in ("id", "babyId", "type")}}
            }
        else:
            raise AssertionError(name)
        return AiohttpClientMockResponse(method, url, status=status, json=body)


@pytest.fixture
def server(enable_custom_integrations, aioclient_mock):
    return Server(aioclient_mock)


async def start(hass, server=WEB):
    flow = await hass.config_entries.flow.async_init(
        DOMAIN, context={"source": SOURCE_USER}
    )
    assert flow["step_id"] == "user"
    return await hass.config_entries.flow.async_configure(
        flow["flow_id"], {"server": server}
    )


@pytest.fixture
async def paired(hass, server):
    pair = await start(hass)
    assert pair["step_id"] == "pair"
    result = await hass.config_entries.flow.async_configure(pair["flow_id"], {})
    await hass.async_block_till_done()
    entry = result["result"]
    assert entry.state == ConfigEntryState.LOADED
    return entry


@pytest.fixture
async def writable(hass, paired):
    flow = await hass.config_entries.options.async_init(paired.entry_id)
    await hass.config_entries.options.async_configure(
        flow["flow_id"], {"allow_writes": True}
    )
    await hass.async_block_till_done()
    return paired
