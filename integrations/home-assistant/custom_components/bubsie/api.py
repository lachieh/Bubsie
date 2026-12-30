"""The Bubsie station protocol. Never pass server responses into HA errors."""

import re
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import UTC, datetime
from typing import Any
from uuid import UUID

from aiohttp import ClientError, ClientSession, ClientTimeout
from yarl import URL

from .const import CARE, TIMERS

REQUEST_CODE = "mutation Pair { requestDeviceCode { code expiresAt } }"
POLL = """
mutation Poll($code: String!) {
  pollDeviceCode(code: $code) { status token refreshToken user { id } }
}
"""
REFRESH = """
mutation Refresh($refresh: String!) {
  refreshToken(refreshToken: $refresh) { token refreshToken user { id } }
}
"""
FAMILY = "query Family { me { id } myBabies { id name } }"
# The server unions the recent page with all active duration events. An empty
# page excludes instant events (including legacy solids) without reading notes.
RECENT = """
query Care($babyId: String!) {
  recentEvents(babyId: $babyId, limit: 0, includeRunning: true) {
    id babyId version type startedAt endedAt
  }
  sleep: lastEvent(babyId: $babyId, type: "sleep") { babyId startedAt }
  feed: lastEvent(babyId: $babyId, type: "feed") { babyId startedAt }
  pump: lastEvent(babyId: $babyId, type: "pump") { babyId startedAt }
  diaper: lastEvent(babyId: $babyId, type: "diaper") { babyId startedAt }
}
"""
CREATE = """
mutation Log($id: String!, $operationId: ID!, $babyId: String!, $type: EventType!,
             $diaperMeta: DiaperMetadataInput, $feedMeta: FeedMetadataInput,
             $pumpMeta: PumpMetadataInput) {
  logEvent(id: $id, operationId: $operationId, babyId: $babyId, type: $type,
           diaperMeta: $diaperMeta, feedMeta: $feedMeta, pumpMeta: $pumpMeta) {
    id babyId type
  }
}
"""
FINISH = """
mutation Finish($id: String!, $operationId: ID!, $version: Int!, $end: String!) {
  updateEvent(id: $id, operationId: $operationId, expectedVersion: $version,
              endedAt: $end) { id babyId type }
}
"""


class Unavailable(Exception):
    """Could not verify the response."""


class Unauthorized(Exception):
    """The station needs new credentials."""


class Refused(Exception):
    """The server declined the operation."""


class CodeTaken(Unavailable):
    """The pairing code collided with another request."""


@dataclass(frozen=True)
class Credentials:
    user_id: str
    token: str = field(repr=False)
    refresh_token: str = field(repr=False)

    @classmethod
    def parse(cls, value: dict) -> Credentials:
        return cls(
            identifier(value["user"]["id"]),
            nonempty(value["token"]),
            nonempty(value["refreshToken"]),
        )


@dataclass(frozen=True)
class Timer:
    id: str
    version: int
    start: datetime


@dataclass(frozen=True)
class Baby:
    name: str
    running: dict[str, list[Timer]]
    last: dict[str, datetime | None]


def nonempty(value: Any) -> str:
    if isinstance(value, str) and value.strip():
        return value
    raise Unavailable


def identifier(value: Any) -> str:
    return str(UUID(nonempty(value)))


def timestamp(value: str) -> datetime:
    instant = datetime.fromisoformat(nonempty(value))
    if instant.tzinfo is None:
        raise Unavailable
    return instant.astimezone(UTC)


def address(value: str, *, origin: bool = False) -> str:
    """Only allow explicit HTTP(S) locations without embedded credentials."""
    try:
        value = value.strip()
        url = URL(value)
        if (
            url.scheme in ("http", "https")
            and url.host
            and url.port
            and url.user is None
            and url.password is None
            and not url.fragment
            and not url.query_string
            and not re.search(r"[\s\\()<>]", value)
            and (not origin or url.path == "/")
        ):
            return str(url.origin() if origin else url)
    except ValueError:
        pass
    raise ValueError("Invalid Bubsie address")


async def _http(session: ClientSession, url: str, **kwargs) -> dict:
    try:
        async with session.request(
            "POST" if kwargs else "GET",
            url,
            allow_redirects=False,
            timeout=ClientTimeout(total=10),
            **kwargs,
        ) as response:
            if response.status == 401:
                raise Unauthorized
            if response.status != 200:
                raise Unavailable
            body = await response.json()
            if not isinstance(body, dict):
                raise Unavailable
            return body
    except ClientError, TimeoutError, ValueError:
        raise Unavailable from None


async def discover(session: ClientSession, origin: str) -> str:
    config = await _http(session, f"{origin}/.well-known/config")
    try:
        endpoint = address(nonempty(config.get("apiUrl")))
    except ValueError:
        raise Unavailable from None
    if origin.startswith("https:") and not endpoint.startswith("https:"):
        raise Unavailable
    return endpoint


async def _graphql(
    session: ClientSession, endpoint: str, query: str, variables: dict, token: str = ""
) -> dict:
    headers = {"Authorization": f"Bearer {token}"} if token else {}
    body = await _http(
        session,
        endpoint,
        json={"query": query, "variables": variables},
        headers=headers,
    )
    if errors := body.get("errors"):
        try:
            codes = {error["extensions"]["code"] for error in errors}
        except TypeError, KeyError:
            raise Unavailable from None
        if "UNAUTHENTICATED" in codes:
            raise Unauthorized
        if "REFUSED" in codes:
            raise Refused
        if "CODE_TAKEN" in codes:
            raise CodeTaken
        raise Unavailable
    if not isinstance(body.get("data"), dict):
        raise Unavailable
    return body["data"]


async def request_code(session: ClientSession, endpoint: str) -> str:
    for _ in range(2):
        try:
            data = await _graphql(session, endpoint, REQUEST_CODE, {})
            code = data["requestDeviceCode"]["code"]
            if re.fullmatch("[A-HJ-NP-Z2-9]{8}", code):
                return code
            raise Unavailable
        except CodeTaken:
            continue
        except KeyError, TypeError:
            raise Unavailable from None
    raise Unavailable


async def poll(session: ClientSession, endpoint: str, code: str) -> Credentials | None:
    try:
        data = await _graphql(session, endpoint, POLL, {"code": code})
        result = data["pollDeviceCode"]
        match result["status"]:
            case "approved":
                return Credentials.parse(result)
            case "pending":
                return None
            case "expired" | "redirected":
                # Pair at the requested origin only, never follow a server change.
                raise Refused
            case _:
                raise Unavailable
    except KeyError, TypeError, ValueError:
        raise Unavailable from None


def _care(baby_id: str, name: str, data: dict) -> Baby:
    running: dict[str, list[Timer]] = {kind: [] for kind in TIMERS}
    if not isinstance(data["recentEvents"], list):
        raise Unavailable
    for event in data["recentEvents"]:
        if event["babyId"] != baby_id:
            raise Unavailable
        # Pausing closes the current interval. It is no longer running.
        if event["endedAt"] is not None:
            continue
        version = event["version"]
        if type(version) is not int or version < 1:
            raise Unavailable
        running[event["type"]].append(
            Timer(identifier(event["id"]), version, timestamp(event["startedAt"]))
        )
    last = {}
    for kind in CARE:
        event = data[kind]
        if event is not None and event["babyId"] != baby_id:
            raise Unavailable
        last[kind] = timestamp(event["startedAt"]) if event else None
    return Baby(name, running, last)


class Station:
    """One pinned endpoint and one account. The coordinator serializes calls."""

    def __init__(
        self,
        session: ClientSession,
        endpoint: str,
        credentials: Credentials,
        save: Callable[[Credentials], None],
    ) -> None:
        self.session = session
        self.endpoint = endpoint
        self.credentials = credentials
        self.save = save

    async def _query(
        self,
        query: str,
        variables: dict,
        *,
        before_retry: Callable[[], None] | None = None,
    ) -> dict:
        try:
            return await _graphql(
                self.session, self.endpoint, query, variables, self.credentials.token
            )
        except Unauthorized:
            pass
        try:
            data = await _graphql(
                self.session,
                self.endpoint,
                REFRESH,
                {"refresh": self.credentials.refresh_token},
            )
            if data["refreshToken"] is None:
                raise Unauthorized
            rotated = Credentials.parse(data["refreshToken"])
        except Refused:
            raise Unauthorized from None
        except KeyError, TypeError, ValueError:
            raise Unavailable from None
        if rotated.user_id != self.credentials.user_id:
            raise Unauthorized
        self.save(rotated)
        self.credentials = rotated
        if before_retry:
            before_retry()
        return await _graphql(
            self.session, self.endpoint, query, variables, rotated.token
        )

    async def family(self) -> dict[str, Baby]:
        try:
            data = await self._query(FAMILY, {})
            if not data["me"] or data["me"]["id"] != self.credentials.user_id:
                raise Unauthorized
            if not isinstance(data["myBabies"], list):
                raise Unavailable
            babies = {}
            for child in data["myBabies"]:
                baby_id = identifier(child["id"])
                if baby_id in babies:
                    raise Unavailable
                recent = await self._query(RECENT, {"babyId": baby_id})
                babies[baby_id] = _care(baby_id, nonempty(child["name"]), recent)
            return babies
        except KeyError, TypeError, ValueError, OverflowError, Refused:
            raise Unavailable from None

    async def write(
        self,
        baby_id: str,
        kind: str,
        variables: dict,
        check_writable: Callable[[], None],
    ) -> None:
        create = "babyId" in variables
        data = await self._query(
            CREATE if create else FINISH, variables, before_retry=check_writable
        )
        if data.get("logEvent" if create else "updateEvent") != {
            "id": variables["id"],
            "babyId": baby_id,
            "type": kind,
        }:
            raise Unavailable
