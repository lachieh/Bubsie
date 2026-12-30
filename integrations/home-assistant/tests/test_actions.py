"""Call native HA actions and check the station's outbound mutations."""

from datetime import datetime
from uuid import UUID

import probatio as vol
import pytest
from homeassistant.const import STATE_UNAVAILABLE
from homeassistant.core import Context
from homeassistant.exceptions import (
    HomeAssistantError,
    ServiceValidationError,
    Unauthorized,
)
from homeassistant.helpers import device_registry as dr
from homeassistant.helpers import service

from .conftest import API, APPROVAL, BABY, SIBLING, START, care, device, error, timer


def call(hass, action="log_diaper", *, child="fern", **data):
    return hass.services.async_call(
        "bubsie", action, {"baby": device(hass, child), **data}, blocking=True
    )


async def test_descriptions(hass, paired):
    descriptions = (await service.async_get_all_descriptions(hass))["bubsie"]
    assert set(descriptions) == {"log_diaper", "start_timer", "finish_timer"}
    for description in descriptions.values():
        assert description["fields"]["baby"]["required"]
        assert "device" in description["fields"]["baby"]["selector"]


async def test_read_only_and_single_target(hass, server, paired):
    with pytest.raises(ServiceValidationError, match="Enable"):
        await call(hass, contents="wet")
    for target in ({}, {"baby": [device(hass), device(hass, "oak")]}, {"baby": "all"}):
        with pytest.raises((vol.Invalid, ServiceValidationError)):
            await hass.services.async_call(
                "bubsie", "log_diaper", {**target, "contents": "wet"}, blocking=True
            )
    assert not server.calls["Log"]


async def test_denied_ha_user(hass, server, writable, hass_read_only_user):
    with pytest.raises(Unauthorized):
        await hass.services.async_call(
            "bubsie",
            "log_diaper",
            {"baby": device(hass), "contents": "wet"},
            blocking=True,
            context=Context(user_id=hass_read_only_user.id),
        )
    assert not server.calls["Log"]


async def test_diaper_retry_uses_same_receipt_across_reload(hass, server, writable):
    for _ in range(2):
        await call(hass, child="oak", contents="both", request_id="same-trigger")
        await hass.config_entries.async_reload(writable.entry_id)
    first, second = server.calls["Log"]
    assert first == second
    assert first["babyId"] == SIBLING
    assert first["type"] == "diaper"
    assert first["diaperMeta"] == {"wet": True, "soiled": True}
    assert UUID(first["operationId"]) != UUID(first["id"])
    await call(hass, contents="wet", request_id="different-trigger")
    assert server.calls["Log"][-1]["id"] != first["id"]


@pytest.mark.parametrize(
    ("timer_type", "extra", "kind", "expected"),
    [
        ("sleep", {}, "sleep", {}),
        (
            "breast",
            {"side": "right"},
            "feed",
            {"feedMeta": {"method": "breast", "side": "right"}},
        ),
        ("bottle", {}, "feed", {"feedMeta": {"method": "bottle"}}),
        ("formula", {}, "feed", {"feedMeta": {"method": "formula"}}),
        ("pump", {}, "pump", {"pumpMeta": {"side": "both"}}),
    ],
)
async def test_timer_roundtrip(
    hass, server, writable, timer_type, extra, kind, expected
):
    await call(hass, "start_timer", timer=timer_type, **extra)
    [create] = server.calls["Log"]
    assert create["type"] == kind and create["babyId"] == BABY
    assert create.items() >= expected.items()
    server.care[BABY] = care(recentEvents=[timer(kind, id=create["id"])])
    with pytest.raises(ServiceValidationError, match="already running"):
        await call(hass, "start_timer", timer=timer_type)
    await call(hass, "finish_timer", timer=kind)
    [finish] = server.calls["Finish"]
    assert finish["id"] == create["id"]
    assert finish["version"] == 3
    assert datetime.fromisoformat(finish["end"]) > datetime.fromisoformat(START)
    assert set(finish) == {"id", "operationId", "version", "end"}
    with pytest.raises(ServiceValidationError):
        await call(hass, "finish_timer", timer=kind)
    assert len(server.calls["Log"]) == len(server.calls["Finish"]) == 1


async def test_stale_or_ambiguous_timer(hass, server, writable):
    server.care[BABY] = care(recentEvents=[timer()])
    await writable.runtime_data.async_refresh()
    server.care[BABY]["recentEvents"][0]["version"] += 1
    with pytest.raises(ServiceValidationError, match="changed"):
        await call(hass, "finish_timer", timer="sleep")
    server.care[BABY] = care(recentEvents=[timer()])
    with pytest.raises(ServiceValidationError, match="changed"):
        await call(hass, "finish_timer", timer="sleep")
    server.care[BABY]["recentEvents"].append(timer())
    await writable.runtime_data.async_refresh()
    with pytest.raises(ServiceValidationError, match="exactly one"):
        await call(hass, "finish_timer", timer="sleep")
    assert not server.calls["Finish"]


async def test_no_fallback_after_archive_or_unload(hass, server, writable):
    target = device(hass)
    del server.children[BABY]
    with pytest.raises(ServiceValidationError, match="no longer"):
        await call(hass, contents="wet")
    assert hass.states.get("sensor.bubsie_fern_last_diaper").state == STATE_UNAVAILABLE
    assert await hass.config_entries.async_unload(writable.entry_id)
    with pytest.raises(ServiceValidationError):
        await hass.services.async_call(
            "bubsie", "log_diaper", {"baby": target, "contents": "wet"}, blocking=True
        )
    assert not server.calls["Log"]


async def test_no_writes_through_outage(hass, server, writable):
    server.replies["Family"].append(503)
    with pytest.raises(HomeAssistantError):
        await call(hass, contents="soiled")
    assert hass.states.get("sensor.bubsie_fern_last_diaper").state == STATE_UNAVAILABLE
    with pytest.raises(HomeAssistantError):
        await call(hass, contents="soiled")
    await writable.runtime_data.async_refresh()
    assert not server.calls["Log"]


async def test_write_auth_retry_and_conflict(hass, server, writable, caplog):
    server.replies["Log"].extend([401, error("REFUSED")])
    server.replies["Refresh"].append(
        {"data": {"refreshToken": {**APPROVAL, "refreshToken": "new-secret"}}}
    )
    with pytest.raises(ServiceValidationError) as exc:
        await call(hass, contents="wet")
    first, second = server.calls["Log"]
    assert first == second
    for private in (
        "new-secret",
        "rotation-secret",
        "station-secret",
        "private-server-detail",
    ):
        assert private not in str(exc.value) + caplog.text
    assert not hass.config_entries.flow.async_progress_by_handler("bubsie")


async def test_same_name_devices_stay_distinct(hass, server, writable):
    first, second = device(hass), device(hass, "oak")
    server.children[SIBLING] = "Fern"
    await writable.runtime_data.async_refresh()
    await hass.async_block_till_done()
    registry = dr.async_get(hass)
    assert registry.async_get(first).name != registry.async_get(second).name
    assert registry.async_get(second).name.startswith("Bubsie Fern")
    await hass.services.async_call(
        "bubsie", "log_diaper", {"baby": second, "contents": "soiled"}, blocking=True
    )
    assert server.calls["Log"][0]["babyId"] == SIBLING


async def test_disabling_actions_during_rotation_prevents_retry(hass, server, writable):
    server.replies["Log"].append(401)
    server.replies["Refresh"].append(
        {"data": {"refreshToken": {**APPROVAL, "refreshToken": "rotated"}}}
    )
    original = server.respond

    async def disable(method, url, request):
        if "mutation Refresh" in request["query"]:
            hass.config_entries.async_update_entry(
                writable, options={"allow_writes": False}
            )
        return await original(method, url, request)

    server.http.clear_requests()

    server.http.post(API, side_effect=disable)
    with pytest.raises(ServiceValidationError, match="Enable"):
        await call(hass, contents="wet")
    assert len(server.calls["Log"]) == 1
    assert writable.data["refresh_token"] == "rotated"


async def test_write_revocation_starts_reauth(hass, server, writable):
    server.replies["Log"].append(error("UNAUTHENTICATED"))
    server.replies["Refresh"].append(error("REFUSED"))
    with pytest.raises(HomeAssistantError, match="Pair"):
        await call(hass, contents="wet")
    await hass.async_block_till_done()
    assert not writable.runtime_data.last_update_success
    assert len(server.calls["Log"]) == 1
    assert len(hass.config_entries.flow.async_progress_by_handler("bubsie")) == 1
