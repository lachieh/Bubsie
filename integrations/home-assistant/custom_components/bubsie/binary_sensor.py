"""Running care timers."""

from homeassistant.components.binary_sensor import (
    BinarySensorDeviceClass,
    BinarySensorEntity,
)
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddConfigEntryEntitiesCallback

from .const import TIMERS
from .coordinator import BubsieEntry
from .entity import CareEntity, add_children

PARALLEL_UPDATES = 0


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BubsieEntry,
    async_add_entities: AddConfigEntryEntitiesCallback,
) -> None:
    add_children(entry, async_add_entities, RunningTimer, TIMERS)


class RunningTimer(CareEntity, BinarySensorEntity):
    _attr_device_class = BinarySensorDeviceClass.RUNNING

    @property
    def is_on(self) -> bool | None:
        if baby := self.coordinator.data.get(self.baby_id):
            return bool(baby.running[self.kind])
        return None

    @property
    def extra_state_attributes(self) -> dict[str, str] | None:
        if self.available:
            timers = self.coordinator.data[self.baby_id].running[self.kind]
            if len(timers) == 1:
                return {"started_at": timers[0].start.isoformat()}
        return None
