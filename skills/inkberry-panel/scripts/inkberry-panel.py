#!/usr/bin/env python3
"""Controls an Inkberry panel in the network at home.

Prints one JSON object. The exit code is 0 if it is done or `pending`, and 1 if not: then `error` is a
word for programs, and `text` says what to do. It never asks anything on the terminal. What the board
answers stands in docs/control.md of Inkberry.
"""

from __future__ import annotations

import argparse
import base64
import errno
import http.client
import io
import ipaddress
import json
import os
import re
import socket
import sys
import tempfile
import time
import uuid
import zipfile
from pathlib import Path
from urllib.parse import quote, unquote, urlencode, urlsplit
from urllib.request import getproxies_environment, proxy_bypass_environment

ACCESS = Path.home() / ".config" / "inkberry-panel" / "access.json"
# Where a board is that nobody has given another name.
USUAL = "inkberry.local"
PORT = 8080
# In seconds: to reach the board, for its answer, which it gives within a minute, and to wait in all
# while the panel is busy.
REACH = 10
ANSWER = 60
PATIENCE = 60
# As the board has them: `is_home` and `HOME_ENDINGS` in crates/core/src/home.rs, and `MOST_BYTES` of a
# photo.
HOME_ENDINGS = (".local", ".lan", ".home", ".home.arpa", ".internal")
HOME_NETWORKS = [
    ipaddress.ip_network(network)
    for network in (
        "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16", "127.0.0.0/8",
        "100.64.0.0/10", "fc00::/7", "fe80::/10", "::1/128",
    )
]
LARGEST_PHOTO = 6 << 20
DAYS = ("mon", "tue", "wed", "thu", "fri", "sat", "sun")
# Why an empty catalog does not mean that there is no such plugin.
NO_STORE = {
    "loading": "The list of the store is still loading. Ask again in a moment.",
    "silent": "The store does not answer, so its plugins are missing here. Try again later.",
    "newer": "The store needs a newer Inkberry, so its plugins are missing here. Update the board.",
    "none": "This Inkberry was built without a store. Plugins come by a link or from a folder.",
}
# What the board tells programs to send, word for word, and how it is said here.
OWN_WORDS = {
    "POST /api/calendars/account with `sign_in` takes it, and then `choose` saves it.":
        "`calendar NAME --sign-in --password` takes it, and then `calendar --choose` saves it.",
    "POST /api/calendars with `replaces` takes it.": "`calendar NAME LINK --replace` takes it.",
    "Send `sign_in` again.": "Run `calendar --sign-in` again.",
    "send `choose` with this `tried` and the `id`": "run `calendar --choose TRIED` with the `id`",
    "`holidays.country`: Send the `id`": "--holidays takes the `id`",
    "Send the `id` of one in `regions`, or `null` for the whole country.":
        "Add --region with the `id` of one in `regions`, or --region \"\" for the whole country.",
    "only known for a region. Send the `id`": "only known for a region. Add --region with the `id`",
    "send its `id` as `region`, or `null` for": "add --region with its `id`, or --region \"\" for",
    "not known for this country. Send `false`.": "not known for this country. Add --school no.",
}
# Of an entry in the catalog, when nobody has searched.
SHORT = ("id", "title", "about", "installed", "update", "withdrawn", "problem")


class Refusal(Exception):
    """Ends the command with this answer."""

    def __init__(self, error: str, text: str, **more: object):
        super().__init__(error)
        self.answer = {"error": error, "text": text, **more}


# The board


def is_home(host: str) -> bool:
    """Whether a host can only be at home. The access goes nowhere else."""
    try:
        if host.startswith("["):
            address = ipaddress.IPv6Address(host[1:-1] if host.endswith("]") else "")
            address = address.ipv4_mapped or address
        else:
            address = ipaddress.IPv4Address(host)
        return any(address in network for network in HOME_NETWORKS)
    except ValueError:
        pass
    host = host.lower()
    for ending in HOME_ENDINGS:
        if host.endswith(ending):
            return len(host) > len(ending)
    # `134744072` and `0x08080808` are other ways to write 8.8.8.8.
    is_number = host.isdigit() or host.startswith("0x")
    return re.fullmatch("[a-z0-9_-]+", host) is not None and not is_number


def home_address(typed: str) -> str:
    """The host and port of what somebody has typed or copied."""
    parts = re.fullmatch(
        r"(?:http://)?(\[[0-9a-fA-F:.]+\]|[A-Za-z0-9._-]+)(?::(\d{1,5}))?(?:/.*)?", typed.strip()
    )
    port = int(parts[2] or PORT) if parts else 0
    if not parts or not is_home(parts[1]) or not 0 < port < 65536:
        raise Refusal(
            "bad_request",
            f"This is no address of a board at home: {typed}. It looks like http://{USUAL}:{PORT} or "
            f"http://192.168.1.20:{PORT}, and stands on the panel beside the code.",
        )
    return f"{parts[1]}:{port}"


def local_proxy(address: str):
    """The sandbox of an assistant can lead everything through a proxy on this computer. One elsewhere
    would get the access, so it is passed over."""
    proxies = getproxies_environment()
    if proxy_bypass_environment(address, proxies):
        return None
    proxy = urlsplit(proxies.get("http") or proxies.get("all") or "")
    is_here = proxy.hostname in ("localhost", "127.0.0.1", "::1")
    return proxy if proxy.scheme == "http" and is_here else None


def in_numbers(address: str) -> str:
    """A Mac looks up to five seconds for an IPv6 address of a `.local` name, which a board need not
    have."""
    host, _, port = address.rpartition(":")
    if not host.lower().endswith(".local"):
        return address
    try:
        return f"{socket.gethostbyname(host)}:{port}"
    except OSError:
        return address


def is_in_sandbox() -> bool:
    """Codex, Claude Code and Cursor each name theirs in the environment."""
    names = [name for name in os.environ if "SANDBOX" in name]
    return any(os.environ[name].lower() not in ("", "0", "false") for name in names)


def blocked() -> Refusal:
    return Refusal(
        "blocked",
        "The sandbox of the assistant keeps this command from the network at home. Ask the person "
        "to let it run outside the sandbox.",
    )


def unreachable(address: str, error: OSError) -> Refusal:
    if isinstance(error, PermissionError) or is_in_sandbox():
        return blocked()
    text = (
        f"No board answers at {address}. Is it switched on, and this computer in the same network? "
        "Its address stands on the panel after holding the first button on the frame for a second, "
        "and on the phone in the address line of its pages. Then run `connect ADDRESS`."
    )
    if sys.platform == "darwin" and error.errno == errno.EHOSTUNREACH:
        text += (
            " On a Mac also see that the terminal is allowed under System Settings, Privacy & "
            "Security, Local Network."
        )
    return Refusal("not_found", text)


def own_words(text: str) -> str:
    """Programs hear of addresses from the board, and people here of commands."""
    for its, own in OWN_WORDS.items():
        text = text.replace(its, own)
    names = {
        "access": "connect --code", "plugins": "add", "calendars": "calendar", "photos": "photo",
    }

    def command(route: re.Match) -> str:
        name, plugin, field = names.get(route[1], route[1]), route[2], route[3]
        return f"`{name}{' ' + plugin if plugin else ''}{' --' + field if field else ''}`"

    route = r'(?:GET|POST) /api/(\w+)(?:/(?:{id}|{name}|account|change|file))*' \
            r'(?: with {"plugin": "(\w+)"}| with a `(\w+)`)?'
    return re.sub(route, command, text)


def request(address, method, path, body=b"", kind="application/json", access=None):
    """The answer of the board: an object, or a picture as bytes. An error is a `Refusal`."""
    headers = {"Host": address, "User-Agent": "inkberry-panel"}
    if method == "POST":
        headers["Origin"] = f"http://{address}"  # the board takes no changes from websites
        headers["Content-Type"] = kind
    if access:
        headers["Cookie"] = f"inkberry={access}"
    proxy = local_proxy(address)
    if proxy:
        path = f"http://{address}{path}"
        if proxy.username:
            word = f"{unquote(proxy.username)}:{unquote(proxy.password or '')}".encode()
            headers["Proxy-Authorization"] = "Basic " + base64.b64encode(word).decode()
    to = proxy.netloc.rpartition("@")[2] if proxy else in_numbers(address)
    connection = http.client.HTTPConnection(to)
    connection.timeout = REACH
    try:
        connection.connect()
    except OSError as error:
        raise unreachable(address, error) from None
    try:
        connection.sock.settimeout(ANSWER)
        connection.request(method, path, body if method == "POST" else None, headers)
        response = connection.getresponse()
        status, content = response.status, response.read()
    except (OSError, http.client.HTTPException):
        raise no_answer() from None
    finally:
        connection.close()

    sent = response.getheader("Content-Type", "")
    if status == 200 and sent == "image/png":
        return content
    try:
        answer = json.loads(content) if sent.startswith("application/json") else None
    except ValueError:
        answer = None
    if not isinstance(answer, dict):
        raise foreign(address, status, is_strange=bool(proxy) and b"Inkberry" not in content)
    if answer.get("error") == "no_such_route":
        raise too_old(address)
    if "error" in answer:
        answer.setdefault("text", "")
    if "text" in answer:
        answer["text"] = own_words(answer["text"])
    if "error" in answer:
        raise Refusal(**answer)
    return answer


def no_answer() -> Refusal:
    return Refusal(
        "no_answer",
        "The board has not answered in time. What you have sent may have happened all the same: look "
        "at `status` before you send it again.",
    )


def too_old(address: str) -> Refusal:
    return Refusal(
        "too_old",
        f"The Inkberry at {address} is too old for this command. Update it on the phone, under "
        "Settings, About.",
    )


def foreign(address: str, status: int, is_strange: bool) -> Refusal:
    """For an answer that is not one of `/api/`. `is_strange`: a proxy gave it, and not Inkberry."""
    if is_strange:
        return blocked()
    if status in (401, 404):
        return too_old(address)
    if status == 403:
        return Refusal(
            "wrong_address",
            f"The board does not know the name in {address} as its own. Run `connect` with its "
            "address in numbers, which stands on the panel beside the code.",
        )
    if status in (413, 504):
        return no_answer()
    return Refusal(
        "not_found",
        f"Something else than Inkberry answers at {address}. Run `connect` with the right address. It "
        "stands on the panel after holding the first button on the frame for a second.",
    )


# The access


def saved() -> dict:
    try:
        kept = json.loads(ACCESS.read_text(encoding="utf-8"))
        return {**kept, "address": home_address(kept["address"])}
    except PermissionError:
        raise not_kept() from None
    except (OSError, ValueError, KeyError, TypeError, AttributeError, Refusal):
        return {}


def save(kept: dict) -> None:
    """Only this user may read it: whoever has the access can change everything on the board."""
    new = ACCESS.with_name(f"access.{os.getpid()}")
    try:
        ACCESS.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        ACCESS.parent.chmod(0o700)
        with open(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
            json.dump(kept, file)
        new.replace(ACCESS)
    except OSError:
        raise not_kept() from None


def not_kept() -> Refusal:
    return Refusal(
        "blocked",
        f"The access is kept in {ACCESS}, and this command may not use that file. Ask the person to "
        "let it run outside the sandbox of the assistant.",
    )


def not_connected() -> Refusal:
    return Refusal(
        "not_connected",
        "This computer has no access to the panel. Run `connect`, and ask the person for the 8 digits "
        "that the panel then shows.",
    )


def ask(method: str, path: str, body: object = None, kind: str = "application/json"):
    """Asks the board with the saved access. Waits only while the panel is busy."""
    kept = saved()
    if "access" not in kept:
        raise not_connected()
    content = body if isinstance(body, bytes) else json.dumps(body or {}).encode()
    end = time.monotonic() + PATIENCE
    while True:
        try:
            return request(kept["address"], method, path, content, kind, kept["access"])
        except Refusal as refusal:
            answer = refusal.answer
            if answer["error"] == "no_access":
                raise not_connected() from None
            rest = answer.get("retry_after")
            if answer["error"] != "busy" or not rest or time.monotonic() + rest > end:
                raise
        time.sleep(rest)


# The commands


def connect(args) -> dict:
    kept = saved()
    address = home_address(args.address) if args.address else kept.get("address", f"{USUAL}:{PORT}")
    if kept.get("address") != address:
        kept = {"address": address}
    if args.code:
        save(kept)  # the digits count only once, so first see whether the file can be written
        sent = {"code": " ".join(args.code)}
        name = socket.gethostname().split(".")[0]
        if name:
            sent["name"] = name
        got = request(address, "POST", "/api/access", json.dumps(sent).encode())
        save({"address": address, **got})
        return {"result": "connected", "address": address, "name": got.get("name")}
    if "access" in kept:
        try:
            request(address, "GET", "/api/status", access=kept["access"])
            return {"result": "connected", "address": address, "name": kept.get("name")}
        except Refusal as refusal:
            if refusal.answer["error"] != "no_access":
                raise
    answer = request(address, "POST", "/api/connect", b"{}")
    save({"address": address})
    text = "Ask the person for the 8 digits on the panel. Then run `connect --code` with them."
    return {**answer, "address": address, "text": text}


def status(_) -> dict:
    return ask("GET", "/api/status")


def command(**order) -> dict:
    return ask("POST", "/api/command", order)


def picture(args) -> dict:
    is_new(args.file)
    end = time.monotonic() + PATIENCE
    while True:
        try:
            content = ask("GET", "/api/picture")
            break
        except Refusal as refusal:
            # The code goes as soon as the picture that is on its way is there.
            is_code = refusal.answer["error"] == "code_on_panel"
            if not is_code or time.monotonic() > end or not status(args).get("drawing"):
                raise
        time.sleep(2)
    return written(args.file, content)


def is_new(file: str | None) -> None:
    if file and os.path.lexists(file):
        raise Refusal("exists", f"{file} is there already, and nothing is overwritten.")


def written(file: str | None, content: bytes) -> dict:
    """Keeps a picture, without a name in the temporary folder."""
    try:
        if file:
            path = Path(file).absolute()
            with path.open("xb") as new:
                new.write(content)
        else:
            number, name = tempfile.mkstemp(prefix="inkberry-", suffix=".png")
            path = Path(name)
            with open(number, "wb") as new:
                new.write(content)
    except OSError as error:
        raise Refusal("not_written", f"The picture cannot be saved: {error}.") from None
    return {"result": "saved", "file": str(path)}


def note(args) -> dict:
    if (args.text is None) != args.clear:
        raise Refusal("bad_request", "Say either the text of the note, or --clear.")
    return ask("POST", "/api/note", {"text": args.text, **named(id=args.id)})


def tasks(args) -> dict:
    words = args.words
    if args.do == "change":
        if len(words) != 2:
            raise Refusal("bad_request", "`tasks change` wants the number of a task and its text.")
        change: object = {str(number(words[0])): words[1]}
    else:
        change = words if args.do == "add" else [number(word) for word in words]
    return ask("POST", "/api/tasks", {args.do: change, **named(id=args.id)})


def number(word: str) -> int:
    if not word.isdecimal():
        raise Refusal("bad_request", f"`{word}` is no task. `status` has the number of each, as `id`.")
    return int(word)


def setup(args) -> dict:
    answer = ask("GET", "/api/setup")
    if not args.id:
        return answer
    for plugin in answer["plugins"]:
        if plugin["id"] == args.id:
            return plugin
    raise Refusal("no_such_plugin", "No plugin in the list has this id. `status` names them all.")


def schedule(args) -> dict:
    body = named(change_every_minutes=args.every, by_hand_minutes=args.by_hand)
    if args.order is not None:
        body["order"] = args.order.split(",")
    return ask("POST", "/api/schedule", something(body))


def plugin(args) -> dict:
    body = {**wishes(args), **named(rest=args.rest)}
    if args.trust:
        body["trust"] = {"site": args.trust[0], "fingerprint": fingerprint(args.trust[1])}
    return ask("POST", f"/api/plugins/{quote(args.id, safe='')}", something(body))


def fingerprint(typed: str) -> str:
    if not re.fullmatch("([0-9A-Fa-f]{2}:){31}[0-9A-Fa-f]{2}", typed):
        text = "The fingerprint has 32 pairs of 0-9 and A-F with `:` between them. Take the whole one " \
               "from `certificate`."
        raise Refusal("bad_request", text)
    return typed


def add(args) -> dict:
    return ask("POST", "/api/plugins", {"plugin": args.plugin, **wishes(args)})


def delete(args) -> dict:
    return ask("POST", f"/api/plugins/{quote(args.id, safe='')}/delete")


def wishes(args) -> dict:
    """What `plugin` and `add` set alike."""
    body = named(look=args.look, view=args.view, out=args.out)
    own = {"name": args.name, "place": place(args.place), "units": args.units}
    # An empty one takes away what is set.
    body.update({key: value or None for key, value in own.items() if value is not None})
    if args.always and (args.hours or args.days):
        raise Refusal("bad_request", "--always is without --hours and --days.")
    if args.always:
        body["hours"] = None
    hours = {}
    if args.hours:
        times = re.fullmatch(r"\s*([\d:]+)\s*[-–]\s*([\d:]+)\s*", args.hours)
        if not times:
            raise Refusal("bad_request", "--hours looks like 06:00-10:00.")
        hours = {"from": times[1], "to": times[2]}
    if args.days:
        hours["days"] = [day.strip() for day in args.days.lower().split(",")]
        if not set(hours["days"]) <= set(DAYS):
            raise Refusal("bad_request", f"--days takes {', '.join(DAYS)}, with commas between them.")
    if hours:
        body["hours"] = hours
    if args.set:
        body["settings"] = {key: value_of(typed) for key, typed in pairs("--set", args.set)}
    if args.secret or args.forget:
        body["secrets"] = {**secrets(args.secret), **dict.fromkeys(args.forget)}
    return body


def value_of(typed: str) -> object:
    """Boxes are `true` or `false`, and calendars a list. Everything else is text as it stands."""
    try:
        value = json.loads(typed)
    except ValueError:
        return typed
    return value if isinstance(value, (bool, list)) else typed


def secrets(keys: list[str], option: str = "--secret") -> dict:
    """A key stands in no command, where others could read it: it comes from the environment, or a line
    of the standard input for each."""
    found = {key: os.environ.get(secret_name(key)) for key in keys}
    missing = [key for key in found if not found[key]]
    if missing:
        lines = [] if sys.stdin.isatty() else sys.stdin.read().split("\n")
        lines = [line.strip() for line in lines if line.strip()]
        if len(lines) != len(missing):
            raise Refusal(
                "bad_request",
                f"The standard input has {len(lines)} lines and not {len(missing)}: one for each "
                f"{option}, unless it is in the environment, such as {secret_name(missing[0])}.",
            )
        found.update(zip(missing, lines))
    return found


def secret_name(key: str) -> str:
    return "INKBERRY_SECRET_" + re.sub(r"\W", "_", key).upper()


def place(typed: str | None) -> object:
    """A name to look for, or one of the `places` that the board has offered."""
    if typed and typed.lstrip().startswith("{"):
        try:
            return json.loads(typed)
        except ValueError:
            raise Refusal("bad_request", "--place is neither a name nor an object.") from None
    return typed


def panel(args) -> dict:
    body = named(
        language=args.lang, units=args.units, clock=args.clock, place=place(args.place),
        rotation=args.rotation, fast=args.fast, light=args.light, labels=args.labels,
    )
    if args.margin:
        body["margins"] = dict(pairs("--margin", args.margin))
        for side, wide in body["margins"].items():
            if not wide.isdecimal():
                raise Refusal("bad_request", "--margin is in millimetres, such as left=3.")
            body["margins"][side] = int(wide)
    if args.button:
        body["buttons"] = dict(pairs("--button", args.button))
    return ask("POST", "/api/panel", something(body))


def named(**values) -> dict:
    """What somebody has said. Everything else stays as it is."""
    return {key: value for key, value in values.items() if value is not None}


def something(body: dict) -> dict:
    if not body:
        raise Refusal("bad_request", "Say what to change. `--help` names it, `setup` shows what is set.")
    return body


def pairs(option: str, typed: list[str]) -> list[tuple[str, str]]:
    split = [word.partition("=") for word in typed]
    if not all(key and equals for key, equals, _ in split):
        raise Refusal("bad_request", f"{option} wants a name and a value with = between them.")
    return [(key, value) for key, _, value in split]


def catalog(args) -> dict:
    answer = ask("POST" if args.now else "GET", "/api/catalog")
    plugins = answer["plugins"]
    words = [word.casefold() for word in args.words]

    def hits(its: dict) -> int:
        text = " ".join(str(its.get(key)) for key in ("id", "title", "about", "category", "author"))
        return sum(word in text.casefold() for word in words)

    if words:  # those that fit best come first
        plugins = sorted(filter(hits, plugins), key=hits, reverse=True)
    else:
        plugins = [{key: its[key] for key in SHORT if key in its} for its in plugins]
    why = NO_STORE.get(answer.get("store"))
    return {**answer, "plugins": plugins, **named(text=why)}


def install(args) -> dict:
    what, path = args.what, "/api/install"
    end = time.monotonic() + PATIENCE
    if args.agree:
        answer = ask("POST", path, {"agree": args.agree})
    elif not what:
        answer = ask("GET", path)
    elif args.update:
        answer = ask("POST", path, {"update": what})
    elif "://" in what:
        answer = ask("POST", path, {"link": what})
    elif "/" in what or what.endswith(".zip"):
        folder = Path(what).expanduser()
        name = re.sub(r"[^\w.-]", "_", folder.resolve().stem)  # the page of the plugin shows it
        answer = send_file(f"{path}/file", "archive", f"{name}.zip", packed(folder))
    else:
        answer = ask("POST", path, {"id": what})
    while answer.get("result") == "pending" and time.monotonic() < end:
        answer = ask("GET", path)
    return answer


def send_file(path: str, field: str, name: str, content: bytes) -> dict:
    """As a form in a browser sends one."""
    mark = uuid.uuid4().hex
    head = f'Content-Disposition: form-data; name="{field}"; filename="{name}"'
    form = f"--{mark}\r\n{head}\r\n\r\n".encode() + content + f"\r\n--{mark}--\r\n".encode()
    return ask("POST", path, form, f"multipart/form-data; boundary={mark}")


def packed(path: Path) -> bytes:
    """A folder as a ZIP file. Links and hidden files stay here: they can lead to what is private."""
    if not path.is_dir():
        return content_of(path)
    if not (path / "plugin.toml").is_file():
        raise Refusal("bad_request", f"{path} is no plugin: it has no plugin.toml.")
    top = Path(path.resolve().name)
    file = io.BytesIO()
    with zipfile.ZipFile(file, "w", zipfile.ZIP_DEFLATED, strict_timestamps=False) as archive:
        for its in sorted(path.rglob("*")):
            name = its.relative_to(path)
            is_hidden = any(part.startswith(".") for part in name.parts)
            if its.is_file() and not its.is_symlink() and not is_hidden:
                try:
                    archive.write(its, top / name)
                except OSError as error:
                    raise unreadable(its, error) from None
    return file.getvalue()


def content_of(path: Path) -> bytes:
    try:
        return path.read_bytes()
    except OSError as error:
        raise unreadable(path, error) from None


def unreadable(path: Path, error: OSError) -> Refusal:
    return Refusal("no_such_file", f"{path} cannot be read: {error.strerror}.")


def uninstall(args) -> dict:
    return ask("POST", "/api/uninstall", {"id": args.id})


def photo(args) -> dict:
    wants = args.look is not None or args.delete or args.fit is not None
    is_mixed = args.delete and (args.look is not None or args.fit is not None)
    if bool(args.name) != wants or is_mixed or (args.file and args.name):
        text = "Say one thing: a FILE to add, or --name with --look, --fit or --delete, or nothing to " \
               "see which photos there are."
        raise Refusal("bad_request", text)
    if args.file:
        return add_photo(args)
    fit = way(args.fit) if args.fit is not None else {}
    is_new(args.look)
    path = f"/api/photos/{quote(args.id or photos(), safe='')}"
    if not args.name:
        return ask("GET", path)
    path += f"/{quote(args.name, safe='')}"
    if args.look is not None:
        return written(args.look, ask("GET", f"{path}?{urlencode(fit)}" if fit else path))
    return ask("POST", path, {"delete": True} if args.delete else fit)


def add_photo(args) -> dict:
    content = content_of(Path(args.file).expanduser())
    if len(content) > LARGEST_PHOTO:
        text = "The photo is too large: at most 6 MB and 2 million pixels. Make it about as large as " \
               "the panel, whose size is in `status`."
        raise Refusal("too_large", text)
    return ask("POST", f"/api/photos/{quote(args.id or photos(), safe='')}", content, "image/*")


def way(typed: str) -> dict:
    """How a photo lies on the panel."""
    if typed in ("auto", "whole", "fill"):
        return {"fit": typed}
    try:
        x, y, size = map(float, typed.split(","))
    except ValueError:
        text = "--fit is auto, whole, fill, or three numbers such as 0.5,0.25,1.2."
        raise Refusal("bad_request", text) from None
    return {"fit": "hand", "x": x, "y": y, "size": size}


def photos() -> str:
    """The plugin with photos, if it is the only one."""
    found = [its["id"] for its in ask("GET", "/api/status")["plugins"] if its["plugin"] == "photos"]
    if not found:
        text = "No plugin with photos is in the list. `add photos` adds one."
        raise Refusal("no_such_plugin", text)
    if len(found) > 1:
        text = f"Several plugins have photos. Name one with --id: {', '.join(found)}."
        raise Refusal("several", text)
    return found[0]


def calendar(args) -> dict:
    """One of several things, and each takes only some of the options."""
    name = args.name
    # What it is for, and whether it says so.
    ways = {
        "link": args.link, "file": args.file, "holidays": args.holidays, "sign_in": args.sign_in,
        "trust": args.trust, "choose": args.choose, "rename": args.rename,
        "check": args.check or None, "disconnect": args.disconnect or None,
    }
    chosen = [way for way, value in ways.items() if value is not None]
    if len(chosen) > 1:
        raise Refusal("bad_request", "Say one thing to do with a calendar. `calendar --help` names all.")
    do = chosen[0] if chosen else "list"
    is_source = do in ("link", "file", "holidays")
    allowed = {
        "--shown-by": (args.shown_by, is_source and not args.replace or do == "choose"),
        "--replace": (args.replace or None, is_source and name),
        "--region": (args.region, do == "holidays"),
        "--school": (args.school, do == "holidays"),
        "--user": (args.user, do == "sign_in"),
        "--password": (args.password or None, do == "sign_in"),
    }
    for option, (value, fits) in allowed.items():
        if value is not None and not fits:
            raise Refusal("bad_request", f"{option} does not belong here. See `calendar --help`.")
    if do in ("rename", "check", "disconnect") and not name:
        raise Refusal("bad_request", f"Say the name of the calendar before --{do}.")

    if do == "list":
        answer = ask("GET", "/api/calendars")
        for its in answer["calendars"]:
            if "problem" in its:
                its["problem"] = own_words(its["problem"])
        found = [its for its in answer["calendars"] if its["name"] == name]
        if name and not found:
            text = "No calendar has this name. `calendar` names them all."
            raise Refusal("no_such_calendar", text)
        return found[0] if name else answer
    if is_source:
        return connect_calendar(args, do)
    if do == "rename":
        return ask("POST", "/api/calendars/change", {"rename": {"name": name, "to": args.rename}})
    if do in ("check", "disconnect"):
        return ask("POST", "/api/calendars/change", {do: name})
    return account(args, do)


def connect_calendar(args, kind: str) -> dict:
    body = named(**{"replaces" if args.replace else "name": args.name})
    if args.shown_by is not None:
        body["shown_by"] = names_of(args.shown_by)
    if kind == "file":
        file = Path(args.file).expanduser()
        name = re.sub(r"[^\w .-]", "_", file.name)
        if body.get("shown_by") == []:
            body["shown_by"] = [""]  # or nothing of it would stand in the address
        query = f"?{urlencode(body, doseq=True)}" if body else ""
        return send_file(f"/api/calendars/file{query}", "calendar", name, content_of(file))
    if kind == "link":
        link = secrets(["link"], "link")["link"] if args.link == "-" else args.link
        return ask("POST", "/api/calendars", {**body, "link": link})
    days = named(country=args.holidays, region=args.region, school=args.school)
    if args.region == "":
        days["region"] = None
    return ask("POST", "/api/calendars", {**body, "holidays": days})


def names_of(typed: str) -> list[str]:
    return [name for name in typed.split(",") if name]


def account(args, step: str) -> dict:
    """Calendars with a name and a password: looking for them, and then choosing some."""
    if step == "sign_in":
        if not args.name and not (args.sign_in and args.user):
            text = "A new sign-in is `calendar --sign-in ADDRESS --user NAME`, with the password in " \
                   "the standard input. For a new password, say the name of a calendar first."
            raise Refusal("bad_request", text)
        body = named(calendar=args.name, address=args.sign_in or None, user=args.user)
        if args.password or not args.name:
            body.update(secrets(["password"], "password"))
    elif step == "trust":
        body = {"tried": args.trust[0], "fingerprint": fingerprint(args.trust[1])}
    else:
        tried, *places = args.choose
        if not all(place.isdecimal() for place in places):
            raise Refusal("bad_request", "--choose takes `tried`, and then the `id` of each calendar.")
        body = {"tried": tried}
        if places:
            body["calendars"] = [int(place) for place in places]
        if args.shown_by is not None:
            body["shown_by"] = names_of(args.shown_by)
    try:
        answer = ask("POST", "/api/calendars/account", {step: body})
    except Refusal as refusal:
        its = refusal.answer
        if its["error"] == "unknown_certificate":
            its["text"] += f" Only then run `calendar --trust {its['tried']} FINGERPRINT`."
        raise
    if answer.get("result") == "found":
        answer["text"] = answer["text"].replace("--choose TRIED", f"--choose {answer['tried']}")
    return answer


def system(args) -> dict:
    return ask("POST", "/api/system", {"do": args.do}) if args.do else ask("GET", "/api/system")


# What people type


class Parser(argparse.ArgumentParser):
    def __init__(self, **more):
        super().__init__(allow_abbrev=False, **more)

    def error(self, message):
        raise Refusal("bad_request", f"{message[:1].upper()}{message[1:]}. See `{self.prog} --help`.")


def yes(word: str) -> bool:
    if word not in ("yes", "no"):
        raise argparse.ArgumentTypeError("say yes or no")
    return word == "yes"


def add_wishes(parser: argparse.ArgumentParser) -> None:
    option = parser.add_argument
    option("--hours", metavar="06:00-10:00", help="show it only at this time of the day")
    option("--days", metavar="mon,tue", help="show it only on these days")
    option("--always", action="store_true", help="show it whenever nothing else is scheduled")
    option("--out", type=yes, metavar="yes|no", help="take it out of the schedule, or put it back")
    option("--name", help="an empty one takes it away")
    option("--look", help="one of `looks` in the setup")
    option("--view", help="one of `views` in the setup")
    option("--place", help="a town, or a `place` that the board has offered; empty: that of the panel")
    option("--units", choices=["metric", "imperial", ""], help="empty: those of the panel")
    option("--set", action="append", default=[], metavar="KEY=VALUE",
           help="a setting; true or false for a box, [\"A\", \"B\"] for calendars; can be repeated")
    option("--secret", action="append", default=[], metavar="KEY",
           help="sets a key from a line of the standard input, or from INKBERRY_SECRET_KEY in the "
                "environment; can be repeated")
    option("--forget", action="append", default=[], metavar="KEY", help="takes a key away")


def parser() -> tuple[Parser, list[str]]:
    """What reads the command line, and the names of all commands."""
    whole = Parser(
        prog="inkberry-panel.py", description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    commands = whole.add_subparsers(metavar="COMMAND", required=True)

    def add_command(name, run, text):
        its = commands.add_parser(name, help=text, description=text)
        its.set_defaults(run=run)
        return its.add_argument

    its = add_command("connect", connect, "get access with the 8 digits on the panel, in two steps")
    its("address", nargs="?", help=f"where the board is, if not at http://{USUAL}:{PORT}")
    its("--code", nargs="+", metavar="DIGITS", help="the second step")
    add_command("status", status, "what is on the panel, and what there is to show")
    its = add_command("show", lambda args: command(show=args.id), "show a plugin")
    its("id")
    add_command("next", lambda _: command(next=True), "go to the next plugin")
    add_command("back", lambda _: command(back=True), "go back to the schedule")
    add_command("refresh", lambda _: command(refresh=True), "get new data and draw again")
    its = add_command("press", lambda args: command(press=args.button),
                      "press a button of the plugin on the panel")
    its("button", help="its id in the status")
    its = add_command("picture", picture, "save what is on the panel as a PNG file")
    its("file", nargs="?", help="a new file; otherwise one in the temporary folder")

    its = add_command("note", note, "write a note, in place of the one that is there")
    its("text", nargs="?")
    its("--clear", action="store_true", help="take the note away")
    its("--id", help="of the plugin, if there are several")
    its = add_command("tasks", tasks, "change the list of tasks")
    its("do", choices=["add", "done", "open", "change", "delete", "order"],
        help="open puts back what was done, order names those that come first")
    its("words", nargs="+", metavar="TASK",
        help="texts to add; otherwise the id of tasks in the status, for change one and its new text")
    its("--id", help="of the plugin, if there are several")

    its = add_command("setup", setup, "what is set and what is possible")
    its("id", nargs="?", help="only of this plugin")
    its = add_command("schedule", schedule, "change the order and the times")
    its("--order", metavar="A,B,C", help="the plugins that come first")
    its("--every", type=int, metavar="MINUTES", help="how often plugins without hours take turns")
    its("--by-hand", type=int, metavar="MINUTES", help="how long something stays that was chosen")
    its = add_command("plugin", plugin, "change a plugin in the list")
    its("id")
    add_wishes(commands.choices["plugin"])
    its("--rest", type=yes, metavar="yes|no", help="not any more today")
    its("--trust", nargs=2, metavar=("SITE", "FINGERPRINT"),
        help="agree to the certificate of a device at home")
    its = add_command("add", add, "add a plugin to the list")
    its("plugin", help="its id in the catalog")
    add_wishes(commands.choices["add"])
    its = add_command("delete", delete, "take a plugin out of the list, with its settings")
    its("id")
    its = add_command("panel", panel, "change what belongs to all plugins")
    its("--lang", help="such as en")
    its("--units", choices=["metric", "imperial"])
    its("--clock", choices=["12", "24"])
    its("--place", help="a town, or a `place` that the board has offered")
    its("--rotation", type=int, help="0, 90, 180 or 270")
    its("--fast", type=yes, metavar="yes|no")
    its("--light", type=yes, metavar="yes|no")
    its("--labels", type=yes, metavar="yes|no", help="of the buttons")
    its("--margin", action="append", metavar="SIDE=MILLIMETRES", help="can be repeated")
    its("--button", action="append", metavar="BUTTON=ROLE", help="can be repeated")

    its = add_command("catalog", catalog, "the plugins that there are, also in the store")
    its("words", nargs="*", metavar="WORD", help="only those with one of these words, and more of each")
    its("--now", action="store_true", help="look for new versions now")
    its = add_command("install", install,
                      "read a plugin and say what it may do; then install it with --agree")
    its("what", nargs="?", metavar="ID|LINK|FOLDER",
        help="a folder or a ZIP file needs a slash, such as ./rates; nothing: wait again for the last")
    its("--agree", metavar="SHA256", help="install exactly this one")
    its("--update", action="store_true", help="read the newest version of an installed one")
    its = add_command("uninstall", uninstall, "delete a plugin by somebody else from the board")
    its("id")
    its = add_command("photo", photo, "add a picture to a plugin with photos, or see and change them")
    its("file", nargs="?", help="a JPEG or PNG to add; nothing: name all that are there")
    its("--name", help="of one that is there, for what follows")
    its("--look", nargs="?", const="", metavar="FILE",
        help="save how the panel shows it, or would with --fit, and change nothing")
    its("--fit", metavar="auto|whole|fill|X,Y,SIZE",
        help="how it lies on the panel; X and Y from 0 to 1 are the point in the middle, and with a "
             "SIZE of 1 it fills the panel; the answer has the `size` that is drawn: never smaller "
             "than whole, and never so close that it looks coarse")
    its("--delete", action="store_true")
    its("--id", help="of the plugin, if there are several")
    its = add_command("calendar", calendar,
                      "connect, change and disconnect calendars; without anything: name them all")
    its("name", nargs="?", help="of the calendar")
    its("link", nargs="?",
        help="connect the calendar behind this link; with - it comes from a line of the standard "
             "input, or from INKBERRY_SECRET_LINK in the environment")
    its("--file", help="connect one from an .ics file")
    its("--holidays", metavar="COUNTRY", help="connect the holidays of a country, such as DE")
    its("--region", help="of the holidays: an `id` that the board has named; empty: the whole country")
    its("--school", type=yes, metavar="yes|no", help="also the holidays of schools")
    its("--replace", action="store_true",
        help="the calendar with this name gets the new link, file or holidays")
    its("--shown-by", metavar="A,B", help="the plugins that show it; otherwise all that can, and with an empty one none")
    its("--sign-in", nargs="?", const="", metavar="ADDRESS",
        help="look for the calendars of an account, with --user and the password in a line of the "
             "standard input or in INKBERRY_SECRET_PASSWORD; after the name of a calendar: of its "
             "account, as it is saved")
    its("--user", help="the name for the sign-in")
    its("--password", action="store_true", help="a new password for the account of this calendar")
    its("--trust", nargs=2, metavar=("TRIED", "FINGERPRINT"),
        help="agree to the certificate that a sign-in has met")
    its("--choose", nargs="+", metavar=("TRIED", "ID"),
        help="connect these of what a sign-in has found, and disconnect the others of the account")
    its("--rename", metavar="NEW")
    its("--check", action="store_true", help="see now whether it opens")
    its("--disconnect", action="store_true")
    its = add_command("system", system, "the version of the board; update, restart or switch it off")
    its("do", nargs="?", choices=["update", "restart", "off"])
    return whole, list(commands.choices)


COMMANDS = parser()[1]


def main() -> int:
    code = 0
    try:
        args = parser()[0].parse_args()
        answer = args.run(args)
    except Refusal as refusal:
        code, answer = 1, refusal.answer
    sys.stdout.reconfigure(encoding="utf-8")
    print(json.dumps(answer, ensure_ascii=False))
    return code


if __name__ == "__main__":
    sys.exit(main())
