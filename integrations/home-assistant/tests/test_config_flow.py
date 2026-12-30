"""Pairing, token rotation and reauthentication in HA's flow manager."""

import asyncio
from uuid import uuid4

import pytest
from homeassistant.config_entries import ConfigEntryState
from homeassistant.const import STATE_UNAVAILABLE
from homeassistant.data_entry_flow import FlowResultType

from .conftest import API, APPROVAL, WEB, error, start


async def test_pairing_and_duplicate(hass, server):
    server.replies["Pair"].append(error("CODE_TAKEN"))
    server.replies["Poll"].append({"data": {"pollDeviceCode": {"status": "pending"}}})
    flow = await start(hass, WEB + "/")
    assert (
        flow["description_placeholders"]["url"] == f"{WEB}/auth/approve?code=ABCD8234"
    )
    assert len(server.calls["Pair"]) == 2
    submit = hass.config_entries.flow.async_configure
    pending = await submit(flow["flow_id"], {})
    assert pending["errors"] == {"base": "pending"}
    result = await submit(flow["flow_id"], {})
    await hass.async_block_till_done()
    assert result["type"] == FlowResultType.CREATE_ENTRY
    assert result["result"].data["endpoint"] == API
    assert server.calls["Poll"] == [{"code": "ABCD8234"}] * 2
    assert (await start(hass))["reason"] == "already_configured"
    for _, _, request, headers in server.http.mock_calls:
        if request and "mutation" in request["query"]:
            assert not headers
        elif request:
            assert headers == {"Authorization": "Bearer station-secret"}


@pytest.mark.parametrize(
    "server_url",
    ["ftp://host", "http://u:p@host", WEB + "/graphql", WEB + "?a=b", "https://"],
)
async def test_invalid_origin(hass, server, server_url):
    flow = await start(hass, server_url)
    assert flow["errors"] == {"server": "invalid_server"}
    assert not server.http.mock_calls


async def test_hosted_declines_insecure_discovery(hass, server):
    server.http.get(
        "https://bubsie.app/.well-known/config",
        json={"apiUrl": "http://example.test/graphql"},
    )
    result = await start(hass, "https://bubsie.app")
    assert result["errors"] == {"base": "cannot_connect"}
    assert not server.calls["Pair"]


@pytest.mark.parametrize("status", ["expired", "redirected"])
async def test_only_pair_on_requested_server(hass, server, status):
    server.replies["Poll"].append(
        {
            "data": {
                "pollDeviceCode": {"status": status, "webUrl": "https://elsewhere.test"}
            }
        }
    )
    flow = await start(hass)
    result = await hass.config_entries.flow.async_configure(flow["flow_id"], {})
    assert result["reason"] == "expired"
    assert not hass.config_entries.async_entries("bubsie")


async def test_rotation_persisted_before_retry(hass, server, paired):
    server.replies["Family"].append(error("UNAUTHENTICATED"))
    server.replies["Refresh"].append(
        {
            "data": {
                "refreshToken": {
                    **APPROVAL,
                    "token": "new-session",
                    "refreshToken": "new-secret",
                }
            }
        }
    )
    await asyncio.gather(
        paired.runtime_data.async_refresh(), paired.runtime_data.async_refresh()
    )
    assert server.calls["Refresh"] == [{"refresh": "rotation-secret"}]
    assert paired.data["refresh_token"] == "new-secret"
    requests = server.http.mock_calls
    refresh = next(
        i
        for i, (_, _, data, _) in enumerate(requests)
        if data and "mutation Refresh" in data["query"]
    )
    assert requests[refresh][3] == {}
    assert requests[refresh + 1][3] == {"Authorization": "Bearer new-session"}
    await hass.config_entries.async_reload(paired.entry_id)
    assert requests[-1][3] == {"Authorization": "Bearer new-session"}


async def test_temporary_refresh_failure_keeps_station(hass, server, paired):
    server.replies["Family"].append(401)
    server.replies["Refresh"].append(503)
    await paired.runtime_data.async_refresh()
    assert not paired.runtime_data.last_update_success
    assert not hass.config_entries.flow.async_progress_by_handler("bubsie")
    assert paired.data["refresh_token"] == "rotation-secret"


@pytest.mark.parametrize("same_user", [True, False])
async def test_revocation_and_reauth(hass, server, writable, same_user):
    server.replies["Family"].append(401)
    server.replies["Refresh"].append(error("REFUSED"))
    await writable.runtime_data.async_refresh()
    await hass.async_block_till_done()
    assert (
        hass.states.get("binary_sensor.bubsie_fern_sleep_timer").state
        == STATE_UNAVAILABLE
    )
    [reauth] = hass.config_entries.flow.async_progress_by_handler("bubsie")
    assert reauth["step_id"] == "reauth_confirm"
    updated = {**APPROVAL, "token": "replacement"}
    if not same_user:
        updated["user"] = {"id": str(uuid4())}
    server.replies["Poll"].append({"data": {"pollDeviceCode": updated}})
    submit = hass.config_entries.flow.async_configure
    pair = await submit(reauth["flow_id"], {})
    assert pair["step_id"] == "pair"
    result = await submit(pair["flow_id"], {})
    await hass.async_block_till_done()
    assert writable.options["allow_writes"]
    assert len(hass.config_entries.async_entries("bubsie")) == 1
    if same_user:
        assert result["reason"] == "reauth_successful"
        assert writable.state == ConfigEntryState.LOADED
        assert writable.data["token"] == "replacement"
        assert writable.runtime_data.last_update_success
    else:
        assert result["reason"] == "wrong_account"
        assert writable.data["token"] == "station-secret"


async def test_http_redirect_is_not_a_pairing_endpoint(hass, server):
    server.http.get(
        "https://bubsie.app/.well-known/config",
        status=302,
        headers={"Location": WEB + "/.well-known/config"},
    )
    result = await start(hass, "https://bubsie.app")
    assert result["errors"] == {"base": "cannot_connect"}
    assert len(server.http.mock_calls) == 1


async def test_restart_during_outage_is_retried(hass, server, paired):
    server.replies["Family"].append(503)
    await hass.config_entries.async_reload(paired.entry_id)
    assert paired.state == ConfigEntryState.SETUP_RETRY
    assert not hass.config_entries.flow.async_progress_by_handler("bubsie")
    assert await hass.config_entries.async_reload(paired.entry_id)
    assert paired.state == ConfigEntryState.LOADED


async def test_rotation_rejects_account_change(hass, server, paired):
    server.replies["Family"].append(401)
    server.replies["Refresh"].append(
        {
            "data": {
                "refreshToken": {
                    **APPROVAL,
                    "refreshToken": "another-account",
                    "user": {"id": str(uuid4())},
                }
            }
        }
    )
    await paired.runtime_data.async_refresh()
    await hass.async_block_till_done()
    assert not paired.runtime_data.last_update_success
    assert paired.data["refresh_token"] == "rotation-secret"
    assert len(hass.config_entries.flow.async_progress_by_handler("bubsie")) == 1
