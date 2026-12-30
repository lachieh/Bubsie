"""Bubsie for Home Assistant."""

from homeassistant.const import Platform
from homeassistant.core import HomeAssistant
from homeassistant.helpers import config_validation as cv
from homeassistant.helpers.typing import ConfigType

from .const import DOMAIN
from .coordinator import BubsieCoordinator, BubsieEntry
from .entity import track_names
from .services import register_actions

PLATFORMS = [Platform.BINARY_SENSOR, Platform.SENSOR]
CONFIG_SCHEMA = cv.config_entry_only_config_schema(DOMAIN)


async def async_setup(hass: HomeAssistant, config: ConfigType) -> bool:
    register_actions(hass)
    return True


async def async_setup_entry(hass: HomeAssistant, entry: BubsieEntry) -> bool:
    coordinator = BubsieCoordinator(hass, entry)
    await coordinator.async_config_entry_first_refresh()
    entry.runtime_data = coordinator
    track_names(entry)
    await hass.config_entries.async_forward_entry_setups(entry, PLATFORMS)
    return True


async def async_unload_entry(hass: HomeAssistant, entry: BubsieEntry) -> bool:
    # Let an outstanding rotation save its replacement before the next setup.
    async with entry.runtime_data.lock:
        return await hass.config_entries.async_unload_platforms(entry, PLATFORMS)
