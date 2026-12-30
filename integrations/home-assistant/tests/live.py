"""Exercise Home Assistant Core against the built Bubsie API and a throwaway DB."""

import asyncio
import os
import socket
import subprocess
import tempfile
from pathlib import Path
from uuid import uuid4

from aiohttp import ClientSession, ThreadedResolver, web
from homeassistant import bootstrap, config_entries, loader
from homeassistant.const import STATE_OFF, STATE_ON, STATE_UNAVAILABLE
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import ServiceValidationError
from homeassistant.helpers import entity_registry as er
from homeassistant.helpers.aiohttp_client import DATA_RESOLVER

ROOT = Path(__file__).resolve().parents[3]


def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


async def exercise(hass, session, origin, endpoint, link):
    """Use a synthetic caregiver solely to approve the station and verify records."""

    async def graphql(query, token=None, **variables):
        headers = {"Authorization": f"Bearer {token}"} if token else {}
        async with session.post(
            endpoint, json={"query": query, "variables": variables}, headers=headers
        ) as response:
            reply = await response.json()
            assert not reply.get("errors")
            return reply["data"]

    user = await graphql(
        "mutation($link:String!){verifyMagicLink(token:$link){ token }}", link=link
    )
    token = user["verifyMagicLink"]["token"]
    await graphql("mutation {createHousehold{id}}", token)
    children = await graphql(
        """mutation {
        a:addBaby(name:"Fern",birthDate:"2026-01-01"){id}
        b:addBaby(name:"Oak",birthDate:"2026-01-01"){id}
    }""",
        token,
    )
    baby = children["a"]["id"]
    flow = hass.config_entries.flow
    result = await flow.async_init("bubsie", context={"source": "user"})
    result = await flow.async_configure(result["flow_id"], {"server": origin})
    code = result["description_placeholders"]["code"]
    approved = await graphql(
        "mutation($code:String!){approveDeviceCode(code:$code)}", token, code=code
    )
    assert approved["approveDeviceCode"]
    result = await flow.async_configure(result["flow_id"], {})
    await hass.async_block_till_done()
    entry = result["result"]
    assert entry.state == config_entries.ConfigEntryState.LOADED
    assert not (await graphql("query {canManageBabies}", entry.data["token"]))[
        "canManageBabies"
    ]
    options = hass.config_entries.options
    opt = await options.async_init(entry.entry_id)
    await options.async_configure(opt["flow_id"], {"allow_writes": True})
    target = er.async_get(hass).async_get("sensor.bubsie_fern_last_diaper").device_id

    async def run(action, **data):
        await hass.services.async_call(
            "bubsie", action, {"baby": target, **data}, blocking=True
        )

    for _ in range(2):
        await run("log_diaper", contents="wet", request_id="same-action")
    for mode, kind in (("sleep", "sleep"), ("breast", "feed"), ("pump", "pump")):
        entity = f"binary_sensor.bubsie_fern_{kind}_timer"
        await run("start_timer", timer=mode)
        assert hass.states.get(entity).state == STATE_ON
        await run("finish_timer", timer=kind, request_id=f"finish-{kind}")
        assert hass.states.get(entity).state == STATE_OFF
    # A duplicate finish after the caregiver starts a new sleep must
    # leave that new interval alone, even when HA has refreshed in between.
    await graphql(
        "mutation($baby:String!){logEvent(babyId:$baby,type:sleep){id}}",
        token,
        baby=baby,
    )
    await entry.runtime_data.async_refresh()
    try:
        await run("finish_timer", timer="sleep", request_id="finish-sleep")
    except ServiceValidationError:
        pass
    else:
        raise AssertionError("A reused operation ID finished a different timer")
    await hass.async_block_till_done()
    assert hass.states.get("binary_sensor.bubsie_fern_sleep_timer").state == STATE_ON
    await run("finish_timer", timer="sleep", request_id="second-sleep")
    records = await graphql(
        """query($a:String!, $b:String!){
        a:recentEvents(babyId:$a){ type startedAt endedAt version }
        b:recentEvents(babyId:$b){ id }
    }""",
        token,
        a=baby,
        b=children["b"]["id"],
    )
    assert not records["b"]
    assert sorted(event["type"] for event in records["a"]) == [
        "diaper",
        "feed",
        "pump",
        "sleep",
        "sleep",
    ]
    for event in records["a"]:
        assert event["endedAt"] >= event["startedAt"]
        assert event["version"] == (1 if event["type"] == "diaper" else 2)

    previous = entry.data["refresh_token"]
    hass.config_entries.async_update_entry(
        entry, data={**entry.data, "token": "expired"}
    )
    assert await hass.config_entries.async_reload(entry.entry_id)
    assert entry.data["refresh_token"] != previous
    await graphql(
        """mutation($id:String!){
        setBabyArchived(id:$id, name:"Fern", confirmedName:"Fern", archived:true)
    }""",
        token,
        id=baby,
    )
    await entry.runtime_data.async_refresh()
    assert hass.states.get("sensor.bubsie_fern_last_diaper").state == STATE_UNAVAILABLE
    assert await hass.config_entries.async_unload(entry.entry_id)


async def main(db, directory):
    api_port = port()
    endpoint = f"http://127.0.0.1:{api_port}/graphql"
    origin = f"http://127.0.0.1:{port()}"
    link = str(uuid4())
    postgres = docker("port", db, "5432/tcp").split(":")[-1]
    env = {
        "PATH": os.environ["PATH"],
        "BUBSIE_API_PORT": str(api_port),
        "BUBSIE_API_DATABASE_URL": f"postgresql://postgres:sample@127.0.0.1:{postgres}/postgres",
        "BUBSIE_API_WEB_URL": origin,
        "BUBSIE_API_JWT_SECRET": str(uuid4()),
        "BUBSIE_API_SMTP_HOST": "localhost",
        "BUBSIE_API_SMTP_FROM": "test@example.invalid",
    }

    # Only the public discovery document is a fixture. GraphQL runs the real API.
    async def config(request):
        return web.json_response({"apiUrl": endpoint})

    app = web.Application()
    app.router.add_get("/.well-known/config", config)
    runner = web.AppRunner(app)
    await runner.setup()
    await web.TCPSite(runner, "127.0.0.1", int(origin.split(":")[-1])).start()
    hass = HomeAssistant(directory)
    loader.async_setup(hass)
    hass.config.skip_pip = True
    # Keep the test on loopback without starting multicast discovery.
    hass.data[DATA_RESOLVER] = ThreadedResolver()
    hass.config_entries = config_entries.ConfigEntries(hass, {})
    node = await asyncio.to_thread(
        subprocess.check_output, ["node", "-p", "process.execPath"], text=True
    )
    process = await asyncio.create_subprocess_exec(
        node.strip(),
        "apps/api/dist/index.js",
        cwd=ROOT,
        env=env,
        stdout=asyncio.subprocess.PIPE,
    )
    try:
        async with asyncio.timeout(45):
            while line := await process.stdout.readline():
                if b"API listening" in line:
                    break
            else:
                raise RuntimeError("API failed to start")
        await asyncio.to_thread(
            docker,
            "exec",
            db,
            "psql",
            "-U",
            "postgres",
            "-c",
            f"INSERT INTO magic_links(email, token, expires_at) VALUES ('sample@example.invalid','{link}',now() + interval '10 minutes')",
        )
        assert await bootstrap.async_load_base_functionality(hass)
        await hass.async_start()
        async with ClientSession() as session:
            await exercise(hass, session, origin, endpoint, link)
    finally:
        if process.returncode is None:
            process.terminate()
        await process.wait()
        await runner.cleanup()
        await hass.async_stop(force=True)


def docker(*args):
    return subprocess.check_output(["docker", *args], text=True, timeout=120).strip()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        db = docker(
            "run",
            "--rm",
            "-d",
            "-p",
            "127.0.0.1::5432",
            "-e",
            "POSTGRES_PASSWORD=sample",
            "postgres:17",
        )
        try:
            docker(
                "exec",
                db,
                "sh",
                "-ec",
                "until pg_isready -h 127.0.0.1 -U postgres; do sleep 1; done",
            )
            asyncio.run(main(db, tmp))
            print("Home Assistant and Bubsie API smoke test passed")
        finally:
            docker("rm", "-f", db)
