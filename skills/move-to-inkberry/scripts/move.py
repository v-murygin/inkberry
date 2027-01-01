#!/usr/bin/env python3
"""Takes plugins with their settings from another program to Inkberry. Runs on the board, with Python 3.11 or newer.

  move.py show PROGRAM OLD INKBERRY              what both have; keys and addresses stay hidden
  move.py write PROGRAM OLD INKBERRY PLAN.json   adds what the plan names; Inkberry has to be stopped

PROGRAM is a name in READERS below, OLD its folder, INKBERRY the folder with `settings.toml`.
"""

import json
import os
import re
import shutil
import sys
import time
import tomllib
from pathlib import Path
from urllib.parse import urlsplit

BUILT_IN = {"calendar", "note", "photos", "tasks", "today", "weather"}
# What comes with InkyPi. Every other plugin is by somebody else, or by the user.
WITH_INKYPI = set(
    "ai_image ai_text apod calendar clock comic countdown github image_album image_folder image_upload image_url "
    "newspaper rss screenshot todo_list unsplash weather wpotd year_progress".split()
)
PRIVATE = re.compile(r"key|token|secret|passw|auth", re.IGNORECASE)
NAME = re.compile(r"[a-z0-9_-]{1,32}")


def hidden(value, name=""):
    """The value without what nobody else should read."""
    if isinstance(value, dict):
        return {key: hidden(its, key) for key, its in value.items()}
    if isinstance(value, list):
        return [hidden(its, name) for its in value]
    if value and PRIVATE.search(name):
        return "(hidden)"
    if isinstance(value, str) and "://" in value:
        return f"(hidden address at {urlsplit(value.strip()).hostname})"
    return value


def environment(inkypi):
    """The keys in `.env` by their names."""
    path = inkypi / ".env"
    found = {}
    for line in path.read_text("utf-8").splitlines() if path.exists() else []:
        name, equals, value = line.strip().removeprefix("export ").partition("=")
        if equals and not name.startswith("#"):
            found[name.strip()] = value.strip().strip("'\"")
    return found


def origin(inkypi, plugin):
    """InkyPi, the repository of somebody else, or the folder alone if it names none."""
    if plugin in WITH_INKYPI:
        return "InkyPi"
    folder = inkypi / "src/plugins" / plugin
    try:
        about = json.loads((folder / "plugin-info.json").read_text("utf-8"))
    except (OSError, ValueError):
        return f"{folder} (missing)"
    return about.get("repository") or str(folder)


def read_inkypi(inkypi):
    """`inkypi` is the folder with `src/` and `.env`."""
    device = json.loads((inkypi / "src/config/device.json").read_text("utf-8"))
    playlists = device.get("playlist_config", {}).get("playlists", [])
    used = {its["plugin_id"] for playlist in playlists for its in playlist["plugins"]}
    there = {its.parent.name for its in (inkypi / "src/plugins").glob("*/plugin-info.json")}
    return {
        "change_every_minutes": (device.get("plugin_cycle_interval_seconds") or 0) // 60,
        "keys": environment(inkypi),
        "lists": [
            {
                "hours": [playlist["start_time"], playlist["end_time"]],
                "plugins": [
                    {
                        "plugin": its["plugin_id"],
                        "from": origin(inkypi, its["plugin_id"]),
                        "name": its["name"],
                        "settings": its["plugin_settings"],
                    }
                    for its in playlist["plugins"]
                ],
            }
            for playlist in playlists
        ],
        "unused": {its: origin(inkypi, its) for its in sorted(there - used - WITH_INKYPI)},
    }


# One for each program. All give the same form: `lists` of plugins with their hours and settings, `keys` by
# their names, `unused` plugins by others with where they are from, and `change_every_minutes`.
READERS = {"inkypi": read_inkypi}


def show(old, inkberry):
    for number, its in enumerate(old["lists"]):
        its["plugins"] = [
            {"old": [number, place], **plugin, "settings": hidden(plugin["settings"])}
            for place, plugin in enumerate(its["plugins"])
        ]
    old["keys"] = sorted(old["keys"])
    settings = tomllib.loads((inkberry / "settings.toml").read_text("utf-8"))
    new = {
        "installed": sorted(its.parent.name for its in (inkberry / "plugins").glob("[!.]*/plugin.toml")),
        "screens": [{key: its[key] for key in ("id", "plugin") if key in its} for its in settings.get("screens", [])],
        "calendars": [its["name"] for its in settings.get("calendars", [])],
        "change_every_minutes": settings.get("change_every_minutes", 0),
        "place": settings.get("place"),
        "imperial": settings.get("imperial", False),
    }
    print(json.dumps({"old": old, "inkberry": new}, indent=2, ensure_ascii=False))


def filled(value, old):
    """The plan with `{"old": [list, plugin, setting, …]}` and `{"env": NAME}` replaced."""
    if isinstance(value, list):
        return [filled(its, old) for its in value]
    if not isinstance(value, dict):
        return value
    if set(value) == {"env"} and isinstance(value["env"], str):
        if not old["keys"].get(value["env"]):
            sys.exit(f"Nothing was written. There is no key {value['env']}")
        return old["keys"][value["env"]]
    if set(value) == {"old"} and isinstance(value["old"], list):
        number, place, *path = value["old"]
        try:
            found = old["lists"][number]["plugins"][place]["settings"]
            for step in path:
                found = found[step]
        except (LookupError, TypeError):
            sys.exit(f"Nothing was written. There is nothing at {value['old']}")
        return found.strip() if isinstance(found, str) else found
    return {key: filled(its, old) for key, its in value.items()}


def misfits(screen, inkberry):
    """What the manifest of an installed plugin does not allow. Never names a value."""
    plugin = screen["plugin"]
    if plugin in BUILT_IN:
        return []
    path = inkberry / "plugins" / plugin / "plugin.toml"
    if not NAME.fullmatch(plugin) or not path.exists():
        return [f"{screen['id']}: the plugin {plugin} is not installed"]
    known = {its["key"]: its for its in tomllib.loads(path.read_text("utf-8")).get("settings", [])}
    settings, secrets = screen.get("settings", {}), screen.get("secrets", {})
    wrong = []
    for key, value in [*settings.items(), *secrets.items()]:
        its = known.get(key)
        if its is None:
            wrong.append(f"{key}: {plugin} has no such setting")
        elif (its["type"] == "secret") != (key in secrets):
            wrong.append(f"{key}: a setting of the type secret belongs into `secrets`, every other into `settings`")
        elif its["type"] == "choice" and value not in its["options"]:
            wrong.append(f"{key}: not one of {', '.join(its['options'])}")
        elif its["type"] == "bool" and not isinstance(value, bool):
            wrong.append(f"{key}: not true or false")
        elif its["type"] in ("text", "address", "secret", "date") and not isinstance(value, str):
            wrong.append(f"{key}: not a text")
        elif its["type"] == "address" and not re.match(r"https?://.", value):
            wrong.append(f"{key}: an address begins with http:// or https://")
        elif its["type"] == "date" and not re.fullmatch(r"(\d{4}-\d\d-\d\d)?", value):
            wrong.append(f"{key}: not a day like 2027-06-19")
    return [f"{screen['id']}: {its}" for its in wrong]


def toml(value):
    if isinstance(value, dict):
        return "{ " + ", ".join(f"{toml(key)} = {toml(its)}" for key, its in value.items()) + " }"
    if isinstance(value, list):
        return "[" + ", ".join(map(toml, value)) + "]"
    return json.dumps(value, ensure_ascii=False).replace("\x7f", "\\u007f")


def replace(path, text, like):
    """Writes the file whole or not at all, for the same user as before, and keeps the old one."""
    if path.exists():
        kept = path.with_name(f"{path.name}.before-move")
        if not kept.exists():
            shutil.copy2(path, kept)
            os.chown(kept, like.st_uid, like.st_gid)
    new = path.with_name(f"{path.name}.moving")
    with open(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w", encoding="utf-8") as file:
        file.write(text)
        file.flush()
        os.fsync(file.fileno())
    os.chown(new, like.st_uid, like.st_gid)
    os.replace(new, path)


def write(old, inkberry, plan):
    plan = filled(json.loads(Path(plan).read_text("utf-8")), old)
    path, states_path = inkberry / "settings.toml", inkberry / "states.json"
    text = path.read_text("utf-8")
    settings = tomllib.loads(text)
    states = json.loads(states_path.read_text("utf-8")) if states_path.exists() else {}
    screens, calendars = plan.get("screens", []), plan.get("calendars", [])

    wrong = []
    ids = {its["id"] for its in settings.get("screens", [])}
    for screen in screens:
        if screen["id"] in ids or not NAME.fullmatch(screen["id"]):
            wrong.append(f"{screen['id']}: this id is taken, or has other signs than a-z, 0-9, - and _")
        ids.add(screen["id"])
        wrong += misfits(screen, inkberry)
        tasks = screen.pop("tasks", None)
        if tasks is not None:
            if screen["plugin"] != "tasks" or len(tasks) > 50 or any(not 1 <= len(its) <= 80 for its in tasks):
                wrong.append(f"{screen['id']}: only the plugin tasks has tasks, at most 50 with 1 to 80 letters each")
            first = time.time_ns() // 1_000_000
            lines = [{"id": first + number, "text": its, "done": None} for number, its in enumerate(tasks)]
            states[screen["id"]] = {"tasks": lines}
        message = screen.pop("message", None)
        if message is not None:
            if screen["plugin"] != "note" or not 1 <= len(message) <= 160:
                wrong.append(f"{screen['id']}: only the plugin note has a message, with 1 to 160 letters")
            now = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
            states[screen["id"]] = {"message": {"text": message, "sent": now, "until": None}}
    names = {its["name"] for its in settings.get("calendars", [])}
    for calendar in calendars:
        if calendar["name"] in names or not 1 <= len(calendar["name"]) <= 40:
            wrong.append(f"calendar {calendar['name']}: the name is taken, or has not 1 to 40 letters")
        names.add(calendar["name"])
    if wrong:
        sys.exit("Nothing was written.\n" + "\n".join(wrong))

    expected = settings | {
        "screens": settings.get("screens", []) + screens,
        "calendars": settings.get("calendars", []) + calendars,
    }
    text = re.sub(r"^(screens|calendars) = \[\]\n", "", text, flags=re.MULTILINE)
    if "change_every_minutes" in plan:
        expected["change_every_minutes"] = plan["change_every_minutes"]
        text = re.sub(r"^change_every_minutes = .*\n", "", text, flags=re.MULTILINE)
        text = f"change_every_minutes = {toml(plan['change_every_minutes'])}\n{text}"
    for name, entries in (("calendars", calendars), ("screens", screens)):
        for entry in entries:
            lines = "".join(f"{key} = {toml(value)}\n" for key, value in entry.items())
            text = f"{text.rstrip()}\n\n[[{name}]]\n{lines}"
    written = tomllib.loads(text)
    if {"screens": [], "calendars": []} | written != expected:
        sys.exit("Nothing was written: the new settings would not be what the plan says.")

    like = path.stat()
    if any(its["plugin"] in ("tasks", "note") for its in screens):
        replace(states_path, json.dumps(states, ensure_ascii=False), like)
    replace(path, text, like)
    print(f"{len(screens)} plugins and {len(calendars)} calendars were added.")


match sys.argv[1:]:
    case ["show", program, old, new] if program in READERS:
        show(READERS[program](Path(old)), Path(new))
    case ["write", program, old, new, plan] if program in READERS:
        write(READERS[program](Path(old)), Path(new), plan)
    case _:
        sys.exit(__doc__)
