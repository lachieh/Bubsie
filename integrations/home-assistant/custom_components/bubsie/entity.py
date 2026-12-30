"""Expose one device per active child, including children added after setup."""

from homeassistant.core import callback
from homeassistant.helpers import device_registry as dr
from homeassistant.helpers.entity_platform import AddConfigEntryEntitiesCallback
from homeassistant.helpers.update_coordinator import CoordinatorEntity

from .const import DOMAIN
from .coordinator import BubsieCoordinator, BubsieEntry


def device_key(entry: BubsieEntry, baby_id: str) -> str:
    return f"{entry.entry_id}:{baby_id}"


def _device_name(entry: BubsieEntry, baby_id: str) -> str:
    family = entry.runtime_data.data
    name = family[baby_id].name
    duplicate = any(
        child.name.casefold() == name.casefold() and key != baby_id
        for key, child in family.items()
    )
    return f"Bubsie {name} ({baby_id[:8]})" if duplicate else f"Bubsie {name}"


@callback
def track_names(entry: BubsieEntry) -> None:
    """Follow Bubsie renames without changing an HA override or device ID."""
    coordinator = entry.runtime_data
    registry = dr.async_get(coordinator.hass)

    @callback
    def update() -> None:
        for baby_id in coordinator.data:
            device = registry.async_get_device_by_identifier(
                (DOMAIN, device_key(entry, baby_id)), entry.entry_id
            )
            if device and device.name != (name := _device_name(entry, baby_id)):
                registry.async_update_device(device.id, name=name)

    entry.async_on_unload(coordinator.async_add_listener(update))


class CareEntity(CoordinatorEntity[BubsieCoordinator]):
    _attr_has_entity_name = True

    def __init__(self, entry: BubsieEntry, baby_id: str, kind: str) -> None:
        super().__init__(entry.runtime_data)
        self.baby_id = baby_id
        self.kind = kind
        key = device_key(entry, baby_id)
        self._attr_unique_id = f"{key}:{kind}"
        self._attr_translation_key = kind
        self._attr_device_info = dr.DeviceInfo(
            identifiers={(DOMAIN, key)},
            name=_device_name(entry, baby_id),
            manufacturer="Bubsie",
        )

    @property
    def available(self) -> bool:
        return super().available and self.baby_id in self.coordinator.data


@callback
def add_children(
    entry: BubsieEntry,
    add: AddConfigEntryEntitiesCallback,
    entity: type[CareEntity],
    kinds: tuple[str, ...],
) -> None:
    coordinator = entry.runtime_data
    known: set[str] = set()

    @callback
    def discover() -> None:
        if new := coordinator.data.keys() - known:
            known.update(new)
            add(entity(entry, baby_id, kind) for baby_id in new for kind in kinds)

    discover()
    entry.async_on_unload(coordinator.async_add_listener(discover))
