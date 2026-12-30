"""Validate the posted automation and run the Assist script as written."""

import re
from pathlib import Path

import yaml
from homeassistant.components.automation.config import PLATFORM_SCHEMA
from homeassistant.components.script.config import SCRIPT_ENTITY_SCHEMA
from homeassistant.core import Context
from homeassistant.helpers.script import Script

from .conftest import BABY, device


async def test_examples(hass, server, writable):
    readme = await hass.async_add_executor_job(
        (Path(__file__).parents[1] / "README.md").read_text
    )
    automation, script = re.findall(r"```yaml\n(.*?)```", readme, re.S)
    config = PLATFORM_SCHEMA(yaml.safe_load(automation))
    assert hass.states.get(config["triggers"][0]["entity_id"])
    definition = SCRIPT_ENTITY_SCHEMA(
        yaml.safe_load(script.replace("0123456789abcdef0123456789abcdef", device(hass)))
    )
    action = Script(hass, definition["sequence"], definition["alias"], "script")
    try:
        await action.async_run(context=Context())
    finally:
        await action.async_unload()
    [diaper] = server.calls["Log"]
    assert diaper["babyId"] == BABY
    assert diaper["diaperMeta"] == {"wet": True, "soiled": False}
