"""Sensor availability and household lifecycle."""

from homeassistant.const import STATE_OFF, STATE_ON, STATE_UNAVAILABLE, STATE_UNKNOWN

from .conftest import BABY, SIBLING, START, care, start, timer


async def test_timers(hass, server, paired):
    assert len(hass.states.async_all()) == 14
    assert hass.states.get("binary_sensor.bubsie_fern_sleep_timer").state == STATE_OFF
    assert hass.states.get("sensor.bubsie_fern_last_feed").state == STATE_UNKNOWN
    server.care[BABY] = care(
        recentEvents=[timer(), timer("feed"), timer("pump", endedAt=START)],
        feed={"babyId": BABY, "startedAt": START},
    )
    server.care[SIBLING] = care(recentEvents=[timer("pump", SIBLING)])
    await paired.runtime_data.async_refresh()
    sleep = hass.states.get("binary_sensor.bubsie_fern_sleep_timer")
    assert sleep.state == STATE_ON
    assert sleep.attributes["started_at"] == "2026-01-02T12:00:00.123000+00:00"
    assert hass.states.get("binary_sensor.bubsie_fern_feed_timer").state == STATE_ON
    assert hass.states.get("binary_sensor.bubsie_fern_pump_timer").state == STATE_OFF
    assert hass.states.get("binary_sensor.bubsie_oak_pump_timer").state == STATE_ON
    assert hass.states.get("binary_sensor.bubsie_oak_sleep_timer").state == STATE_OFF
    assert hass.states.get("sensor.bubsie_fern_last_feed").state.startswith(
        "2026-01-02T12:00:00"
    )


async def test_archive_restore_and_new_child(hass, server, paired):
    server.children.clear()
    await paired.runtime_data.async_refresh()
    assert (
        hass.states.get("binary_sensor.bubsie_fern_sleep_timer").state
        == STATE_UNAVAILABLE
    )
    server.children.update(
        {BABY: "Fern", "a9a05830-d749-4971-9c6c-9f8126545d99": "Ash"}
    )
    await paired.runtime_data.async_refresh()
    await hass.async_block_till_done()
    assert hass.states.get("binary_sensor.bubsie_fern_sleep_timer").state == STATE_OFF
    assert hass.states.get("binary_sensor.bubsie_ash_sleep_timer").state == STATE_OFF
    assert (
        hass.states.get("binary_sensor.bubsie_oak_sleep_timer").state
        == STATE_UNAVAILABLE
    )


async def test_malformed_and_cross_child_results_fail_closed(hass, server, paired):
    for record in (
        timer(baby=SIBLING),
        timer(startedAt="2025-12-12"),
        timer(version=None),
    ):
        server.care[BABY] = care(recentEvents=[record])
        await paired.runtime_data.async_refresh()
        assert (
            hass.states.get("binary_sensor.bubsie_fern_sleep_timer").state
            == STATE_UNAVAILABLE
        )
    server.care[BABY] = care()
    await paired.runtime_data.async_refresh()
    assert hass.states.get("binary_sensor.bubsie_fern_sleep_timer").state == STATE_OFF


async def test_no_children_on_first_poll(hass, server):
    server.children.clear()
    flow = await start(hass)
    result = await hass.config_entries.flow.async_configure(flow["flow_id"], {})
    await hass.async_block_till_done()
    assert not hass.states.async_all()
    server.children[SIBLING] = "Oak"
    await result["result"].runtime_data.async_refresh()
    await hass.async_block_till_done()
    assert len(hass.states.async_all()) == 7
