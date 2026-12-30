"""Most recent care timestamps."""

from datetime import datetime

from homeassistant.components.sensor import SensorDeviceClass, SensorEntity
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddConfigEntryEntitiesCallback

from .const import CARE
from .coordinator import BubsieEntry
from .entity import CareEntity, add_children

PARALLEL_UPDATES = 0


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BubsieEntry,
    async_add_entities: AddConfigEntryEntitiesCallback,
) -> None:
    add_children(entry, async_add_entities, LastCare, CARE)


class LastCare(CareEntity, SensorEntity):
    _attr_device_class = SensorDeviceClass.TIMESTAMP

    @property
    def native_value(self) -> datetime | None:
        if baby := self.coordinator.data.get(self.baby_id):
            return baby.last[self.kind]
        return None
