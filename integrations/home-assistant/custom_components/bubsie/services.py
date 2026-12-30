"""Care actions target one Bubsie device, never the first active child."""

from uuid import NAMESPACE_URL, uuid5

import probatio as vol
from homeassistant.config_entries import ConfigEntryState
from homeassistant.core import HomeAssistant, ServiceCall, callback
from homeassistant.exceptions import ServiceValidationError
from homeassistant.helpers import device_registry as dr
from homeassistant.helpers.service import async_register_admin_service
from homeassistant.util import dt as dt_util

from .const import DOMAIN, TIMERS
from .coordinator import BubsieEntry
from .entity import device_key

COMMON = {
    vol.Required("baby"): str,
    vol.Optional("request_id"): vol.All(str, vol.Length(min=1, max=128)),
}
ACTIONS = {
    "log_diaper": {vol.Required("contents"): vol.In(("wet", "soiled", "both"))},
    "start_timer": {
        vol.Required("timer"): vol.In(("sleep", "breast", "bottle", "formula", "pump")),
        vol.Optional("side"): vol.In(("left", "right", "both")),
    },
    "finish_timer": {vol.Required("timer"): vol.In(TIMERS)},
}


@callback
def register_actions(hass: HomeAssistant) -> None:
    for action, fields in ACTIONS.items():
        async_register_admin_service(
            hass, DOMAIN, action, handle_action, schema=vol.Schema({**COMMON, **fields})
        )


def _target(call: ServiceCall) -> tuple[BubsieEntry, str]:
    device, entry = dr.async_get_device_and_config_entry_for_domain(
        call.hass, call.data["baby"], domain=DOMAIN
    )
    if (
        not device
        or device.disabled_by
        or not entry
        or entry.state != ConfigEntryState.LOADED
    ):
        raise ServiceValidationError("Choose an available Bubsie device")
    coordinator = entry.runtime_data
    coordinator.check_writable()
    matches = [
        baby_id
        for baby_id in coordinator.data
        if (DOMAIN, device_key(entry, baby_id)) in device.identifiers
    ]
    if len(matches) != 1:
        raise ServiceValidationError("Choose one active baby")
    return entry, matches[0]


async def handle_action(call: ServiceCall) -> None:
    entry, baby_id = _target(call)
    coordinator = entry.runtime_data
    data = call.data
    kind = data.get("timer", "diaper")
    # Bubsie receipts bind a UUID to the whole command. The same request can
    # never finish a replacement timer, even after a Home Assistant restart.
    request = data.get("request_id", f"{call.context.id}/{kind}")
    operation = uuid5(
        NAMESPACE_URL, f"{entry.unique_id}/{baby_id}/{call.service}/{request}"
    )
    variables: dict = {"operationId": str(operation)}
    if call.service == "finish_timer":
        timers = coordinator.data[baby_id].running[kind]
        if len(timers) != 1:
            raise ServiceValidationError("Check Bubsie for exactly one running timer")
        timer = timers[0]
        end = dt_util.utcnow()
        if end < timer.start:
            raise ServiceValidationError(
                "Check the timer start and Home Assistant clock"
            )
        variables.update(
            id=timer.id,
            version=timer.version,
            end=end.isoformat(timespec="milliseconds"),
        )
    else:
        if "side" in data and kind not in ("pump", "breast"):
            raise ServiceValidationError("Choose a side only for nursing or pumping")
        if kind == "diaper":
            variables["diaperMeta"] = {
                "wet": data["contents"] in ("wet", "both"),
                "soiled": data["contents"] in ("soiled", "both"),
            }
        elif kind == "pump":
            variables["pumpMeta"] = {"side": data.get("side", "both")}
        elif kind != "sleep":
            feed = {"method": kind}
            if kind == "breast" and "side" in data:
                feed["side"] = data["side"]
            variables["feedMeta"] = feed
            kind = "feed"
        # Omission of startedAt uses the server clock and makes replays identical.
        variables.update(id=str(uuid5(operation, "event")), babyId=baby_id, type=kind)
    await coordinator.async_write(baby_id, kind, variables)
