"""Pair directly with the chosen Bubsie server, including during reauth."""

from collections.abc import Mapping
from typing import Any

import probatio as vol
from homeassistant.config_entries import (
    SOURCE_REAUTH,
    ConfigEntry,
    ConfigFlow,
    ConfigFlowResult,
    OptionsFlow,
)
from homeassistant.core import callback
from homeassistant.helpers.aiohttp_client import async_get_clientsession

from . import api
from .const import ALLOW_WRITES, DEFAULT_SERVER, DOMAIN


class BubsieConfigFlow(ConfigFlow, domain=DOMAIN):
    """Pair one station per web origin."""

    _origin: str
    _endpoint: str
    _code: str

    @staticmethod
    @callback
    def async_get_options_flow(config_entry: ConfigEntry) -> OptionsFlow:
        return BubsieOptionsFlow()

    async def async_step_user(self, user_input: dict | None = None) -> ConfigFlowResult:
        errors = {}
        if user_input is not None:
            try:
                self._origin = api.address(user_input["server"], origin=True)
                await self.async_set_unique_id(self._origin)
                self._abort_if_unique_id_configured()
                return await self._begin()
            except ValueError:
                errors["server"] = "invalid_server"
            except api.Unavailable, api.Unauthorized, api.Refused:
                errors["base"] = "cannot_connect"
        return self.async_show_form(
            step_id="user",
            data_schema=vol.Schema(
                {vol.Required("server", default=DEFAULT_SERVER): str}
            ),
            errors=errors,
        )

    async def async_step_reauth(
        self, entry_data: Mapping[str, Any]
    ) -> ConfigFlowResult:
        self._origin = entry_data["server"]
        return await self.async_step_reauth_confirm()

    async def async_step_reauth_confirm(
        self, user_input: dict | None = None
    ) -> ConfigFlowResult:
        errors = {}
        if user_input is not None:
            try:
                return await self._begin()
            except api.Unavailable, api.Unauthorized, api.Refused:
                errors["base"] = "cannot_connect"
        return self.async_show_form(
            step_id="reauth_confirm",
            data_schema=vol.Schema({}),
            description_placeholders={"server": self._origin},
            errors=errors,
        )

    async def _begin(self) -> ConfigFlowResult:
        session = async_get_clientsession(self.hass)
        self._endpoint = await api.discover(session, self._origin)
        self._code = await api.request_code(session, self._endpoint)
        return await self.async_step_pair()

    async def async_step_pair(self, user_input: dict | None = None) -> ConfigFlowResult:
        errors = {}
        if user_input is not None:
            try:
                credentials = await api.poll(
                    async_get_clientsession(self.hass), self._endpoint, self._code
                )
            except api.Refused:
                return self.async_abort(reason="expired")
            except api.Unavailable, api.Unauthorized:
                errors["base"] = "cannot_connect"
            else:
                if credentials:
                    return self._complete(credentials)
                errors["base"] = "pending"
        return self.async_show_form(
            step_id="pair",
            data_schema=vol.Schema({}),
            description_placeholders={
                "url": f"{self._origin}/auth/approve?code={self._code}",
                "code": self._code,
                "server": self._origin,
            },
            errors=errors,
        )

    @callback
    def _complete(self, credentials: api.Credentials) -> ConfigFlowResult:
        data = {
            "server": self._origin,
            "endpoint": self._endpoint,
            "user_id": credentials.user_id,
            "token": credentials.token,
            "refresh_token": credentials.refresh_token,
        }
        if self.source == SOURCE_REAUTH:
            entry = self._get_reauth_entry()
            if entry.data["user_id"] != credentials.user_id:
                return self.async_abort(reason="wrong_account")
            return self.async_update_reload_and_abort(entry, data=data)
        self._abort_if_unique_id_configured()
        return self.async_create_entry(title=self._origin, data=data)


class BubsieOptionsFlow(OptionsFlow):
    """The service handler checks the current option for every write."""

    async def async_step_init(self, user_input: dict | None = None) -> ConfigFlowResult:
        if user_input is not None:
            return self.async_create_entry(data=user_input)
        return self.async_show_form(
            step_id="init",
            data_schema=vol.Schema(
                {
                    vol.Required(
                        ALLOW_WRITES,
                        default=self.config_entry.options.get(ALLOW_WRITES, False),
                    ): bool
                }
            ),
        )
