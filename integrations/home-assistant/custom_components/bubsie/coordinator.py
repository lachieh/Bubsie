"""Serialize station reads, refresh rotation and care actions."""

import asyncio
import logging
from datetime import timedelta

from homeassistant.config_entries import ConfigEntry, ConfigEntryState
from homeassistant.core import HomeAssistant, callback
from homeassistant.exceptions import (
    ConfigEntryAuthFailed,
    HomeAssistantError,
    ServiceValidationError,
)
from homeassistant.helpers.aiohttp_client import async_get_clientsession
from homeassistant.helpers.update_coordinator import DataUpdateCoordinator, UpdateFailed

from . import api
from .const import ALLOW_WRITES, DOMAIN

type BubsieEntry = ConfigEntry[BubsieCoordinator]


def _check_timer(baby: api.Baby, kind: str, variables: dict) -> None:
    if kind == "diaper":
        return
    active = baby.running[kind]
    if "version" not in variables:
        if active:
            raise ServiceValidationError("This timer is already running")
        return
    if len(active) != 1 or (active[0].id, active[0].version) != (
        variables["id"],
        variables["version"],
    ):
        raise ServiceValidationError("The timer changed. Check Bubsie first.")


class BubsieCoordinator(DataUpdateCoordinator[dict[str, api.Baby]]):
    """All entities share one consistent set of recent records."""

    config_entry: BubsieEntry

    def __init__(self, hass: HomeAssistant, entry: BubsieEntry) -> None:
        super().__init__(
            hass,
            logging.getLogger(__name__),
            config_entry=entry,
            name=DOMAIN,
            update_interval=timedelta(seconds=30),
            always_update=False,
        )
        self.lock = asyncio.Lock()
        self.station = api.Station(
            async_get_clientsession(hass),
            entry.data["endpoint"],
            api.Credentials(
                entry.data["user_id"], entry.data["token"], entry.data["refresh_token"]
            ),
            self._save,
        )

    @callback
    def _save(self, credentials: api.Credentials) -> None:
        entry = self.config_entry
        if entry.data["refresh_token"] != self.station.credentials.refresh_token:
            raise api.Unavailable
        self.hass.config_entries.async_update_entry(
            entry,
            data={
                **entry.data,
                "token": credentials.token,
                "refresh_token": credentials.refresh_token,
            },
        )

    async def _read(self) -> dict[str, api.Baby]:
        async with asyncio.timeout(25):
            return await self.station.family()

    async def _async_update_data(self) -> dict[str, api.Baby]:
        async with self.lock:
            try:
                if self.config_entry.state not in (
                    ConfigEntryState.SETUP_IN_PROGRESS,
                    ConfigEntryState.LOADED,
                ):
                    raise api.Unavailable
                return await self._read()
            except api.Unauthorized:
                raise ConfigEntryAuthFailed("Pair this station again") from None
            except api.Unavailable, TimeoutError:
                raise UpdateFailed("Could not read the Bubsie family") from None

    def check_writable(self) -> None:
        entry = self.config_entry
        if (
            entry.state != ConfigEntryState.LOADED
            or entry.runtime_data is not self
            or entry.data["refresh_token"] != self.station.credentials.refresh_token
        ):
            raise ServiceValidationError("This Bubsie station is no longer available")
        if not entry.options.get(ALLOW_WRITES):
            raise ServiceValidationError("Enable care actions in Bubsie settings first")
        if not self.last_update_success:
            raise HomeAssistantError(
                "Bubsie is unavailable. Refresh before trying again."
            )

    async def async_write(self, baby_id: str, kind: str, variables: dict) -> None:
        """Never queue writes. Recheck the exact child and timer before delivery."""
        async with self.lock:
            self.check_writable()
            try:
                family = await self._read()
                self.check_writable()
                if family != self.data:
                    self.async_set_updated_data(family)
                if baby_id not in family:
                    raise ServiceValidationError("This baby is no longer available")
                _check_timer(family[baby_id], kind, variables)
                await self.station.write(baby_id, kind, variables, self.check_writable)
            except api.Unauthorized:
                self.async_set_update_error(
                    ConfigEntryAuthFailed("Pair this station again")
                )
                self.config_entry.async_start_reauth_if_available(self.hass)
                raise HomeAssistantError("Pair this station again") from None
            except api.Refused:
                self.config_entry.async_create_task(
                    self.hass, self.async_refresh(), "Refresh after conflict"
                )
                raise ServiceValidationError(
                    "Bubsie declined the change. Check the current log."
                ) from None
            except api.Unavailable, TimeoutError:
                self.async_set_update_error(UpdateFailed("Could not reach Bubsie"))
                raise HomeAssistantError(
                    "Change unconfirmed. Check Bubsie before retrying."
                ) from None
        await self.async_refresh()
