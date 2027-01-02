#!/usr/bin/env python3
"""Tests of skills/inkberry-panel: the tool against a made-up board. `./verify lint` runs them."""

import importlib.util
import io
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
import threading
import unittest
import zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
SKILL = ROOT / "skills" / "inkberry-panel"
TOOL = SKILL / "scripts" / "inkberry-panel.py"
ACCESS = "5f" * 32
PRINT = ":".join(["AB"] * 32)
PICTURE = b"\x89PNG\r\n\x1a\nmade up"
STATUS = {
    "api": 1,
    "drawing": False,
    "plugins": [{"id": "pictures", "plugin": "photos"}, {"id": "note", "plugin": "note"}],
}
BUSY = {"error": "busy", "text": "The panel gets another picture just now.", "retry_after": 1}

spec = importlib.util.spec_from_file_location("inkberry_panel", TOOL)
tool = importlib.util.module_from_spec(spec)
sys.dont_write_bytecode = True  # the folder of the skill stays as it is
spec.loader.exec_module(tool)


class Handler(BaseHTTPRequestHandler):
    def answer(self):
        board = self.server.board
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        path = self.path.replace(f"http://{board.address}", "")  # a proxy gets the whole address
        board.asked.append((self.command, path, self.headers, body))
        answers = board.answers.get(f"{self.command} {path}", [(404, "nothing here")])
        status, answer = answers.pop(0) if len(answers) > 1 else answers[0]
        kind = "text/plain"
        if isinstance(answer, dict):
            kind, answer = "application/json", json.dumps(answer)
        elif isinstance(answer, bytes):
            kind = "image/png"
        answer = answer if isinstance(answer, bytes) else answer.encode()
        self.send_response(status)
        if 300 <= status < 400:
            self.send_header("Location", f"http://{board.address}/api/elsewhere")
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(answer)))
        self.end_headers()
        self.wfile.write(answer)

    do_GET = do_POST = answer

    def log_message(self, *_):
        pass


class Board:
    """Gives the answers of a test, one after the other; the last one stays."""

    def __init__(self):
        self.answers = {}
        self.asked = []
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.board = self
        self.address = "127.0.0.1:%d" % self.server.server_port
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def says(self, request, *answers):
        self.answers[request] = [
            answer if isinstance(answer, tuple) else (200, answer) for answer in answers
        ]

    def bodies(self, path):
        return [json.loads(body) for _, its, _, body in self.asked if its == path and body]

    def close(self):
        self.server.shutdown()
        self.server.server_close()


class Case(unittest.TestCase):
    def setUp(self):
        self.board = Board()
        self.addCleanup(self.board.close)
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        self.file = self.home / ".config" / "inkberry-panel" / "access.json"

    def run_tool(self, *words, typed="", **environment):
        """The exit code and what it prints, which is one JSON object and nothing else."""
        environment = {"HOME": str(self.home), "PATH": os.environ["PATH"], **environment}
        done = subprocess.run(
            [sys.executable, str(TOOL), *words],
            input=typed, capture_output=True, text=True, env=environment, cwd=self.home, timeout=60,
        )
        self.assertEqual(done.stderr, "")
        return done.returncode, json.loads(done.stdout)

    def done(self, *words, **more):
        code, answer = self.run_tool(*words, **more)
        self.assertEqual(code, 0, answer)
        return answer

    def refused(self, error, *words, **more):
        code, answer = self.run_tool(*words, **more)
        self.assertEqual((code, answer["error"]), (1, error), answer)
        self.assertTrue(answer["text"])
        return answer

    def sign_in(self, address=None):
        self.file.parent.mkdir(parents=True, exist_ok=True)
        kept = {"address": address or self.board.address, "access": ACCESS, "name": "mac (AI)"}
        self.file.write_text(json.dumps(kept))

    def sends(self, path, body, *words, **more):
        """Runs the command, which has to send exactly this once."""
        self.board.asked.clear()
        self.board.says(f"POST {path}", {"result": "saved"})
        self.done(*words, **more)
        self.assertEqual(self.board.bodies(path), [body], words)


class Connecting(Case):
    def test_in_two_halves(self):
        self.board.says("POST /api/connect", {"result": "asked", "seconds": 15})
        answer = self.done("connect", f"http://{self.board.address}/")
        self.assertEqual((answer["result"], answer["address"]), ("asked", self.board.address))

        self.refused("not_connected", "status")
        self.board.says("POST /api/access", {"access": ACCESS, "name": "mac (AI)"})
        for code in [["4839 2071"], ["4839", "2071"], ["48392071"]]:
            answer = self.done("connect", "--code", *code)
            self.assertEqual(answer["result"], "connected")
            self.assertNotIn(ACCESS, json.dumps(answer))
            sent = self.board.bodies("/api/access")[-1]
            self.assertEqual(sent["code"].replace(" ", ""), "48392071")
            self.assertNotIn(".", sent.get("name", ""))

        self.assertEqual(stat.S_IMODE(self.file.stat().st_mode), 0o600)
        self.assertEqual(stat.S_IMODE(self.file.parent.stat().st_mode), 0o700)
        self.assertEqual([self.file], list(self.file.parent.iterdir()))

    def test_a_wrong_code_keeps_the_address(self):
        self.board.says("POST /api/connect", {"result": "shown"})
        self.done("connect", self.board.address)
        wrong = {"error": "wrong_code", "text": "This is not the code."}
        self.board.says("POST /api/access", (401, wrong), {"access": ACCESS, "name": "mac (AI)"})
        self.refused("wrong_code", "connect", "--code", "11112222")
        self.done("connect", "--code", "48392071")

    def test_an_access_that_works_needs_no_code(self):
        self.sign_in()
        self.board.says("GET /api/status", STATUS)
        self.assertEqual(self.done("connect")["result"], "connected")
        self.assertEqual(self.board.bodies("/api/connect"), [])

        self.board.says("GET /api/status", (401, {"error": "no_access", "text": "Gone."}))
        self.board.says("POST /api/connect", {"result": "shown"})
        self.assertEqual(self.done("connect")["result"], "shown")

    def test_the_file_is_tried_before_the_digits_are_used_up(self):
        (self.home / ".config").mkdir(mode=0o500)
        if os.access(self.home / ".config", os.W_OK):
            self.skipTest("root may write everywhere")
        self.refused("blocked", "connect", self.board.address, "--code", "48392071")
        self.assertEqual(self.board.asked, [])

    def test_only_at_home(self):
        # As crates/core/tests/home.rs.
        for host in ["192.168.1.20", "172.31.255.254", "169.254.7.7", "100.64.0.1", "[::1]",
                     "[fd12::7]", "[fe80::1]", "[::ffff:192.168.1.20]", "printer", "box.lan",
                     "Box.LOCAL", "nas.home", "nas.home.arpa", "a.b.internal"]:
            self.assertTrue(tool.is_home(host), host)
        for host in ["", "example.com", "8.8.8.8", "172.32.0.1", "100.128.0.1", "192.169.1.1",
                     "[2606:4700::1111]", "[::ffff:8.8.8.8]", "[::1", ".lan", "evil-lan.com",
                     "box.lan.example.com", "home.example", "134744072", "0x08080808"]:
            self.assertFalse(tool.is_home(host), host)
        for address in ["example.com", "http://8.8.8.8:8080", "me@inkberry.local",
                        "https://inkberry.local", "inkberry.local:99999", "a b"]:
            self.refused("bad_request", "connect", address)

    def test_an_address_without_a_port(self):
        for typed, address in [("inkberry.local", "inkberry.local:8080"),
                               ("http://192.168.1.20/sign-in", "192.168.1.20:8080"),
                               ("[fd12::7]:8081", "[fd12::7]:8081")]:
            self.assertEqual(tool.home_address(typed), address)


class Asking(Case):
    def test_says_who_it_is_and_where_it_comes_from(self):
        self.sign_in()
        self.board.says("GET /api/status", STATUS)
        self.assertEqual(self.done("status"), STATUS)
        self.sends("/api/command", {"show": "weather"}, "show", "weather")
        *_, (_, _, headers, _) = self.board.asked
        self.assertEqual(headers["Host"], self.board.address)
        self.assertEqual(headers["Origin"], f"http://{self.board.address}")
        self.assertEqual(headers["Cookie"], f"inkberry={ACCESS}")

    def test_an_access_that_was_removed(self):
        self.sign_in()
        self.board.says("GET /api/status", (401, {"error": "no_access", "text": "Gone."}))
        self.assertIn("`connect`", self.refused("not_connected", "status")["text"])

    def test_names_its_own_commands(self):
        self.sign_in()
        text = "Look at GET /api/status. POST /api/plugins adds one. Ask with POST /api/connect, " \
               "then POST /api/access."
        self.board.says("POST /api/command", (409, {"error": "failed", "text": text}))
        text = self.refused("failed", "next")["text"]
        self.assertEqual(text, "Look at `status`. `add` adds one. Ask with `connect`, then "
                               "`connect --code`.")
        # Word for word as the board says them.
        for text, own in [
            ('No plugin for this is in the list. POST /api/plugins with {"plugin": "note"} adds one.',
             "No plugin for this is in the list. `add note` adds one."),
            ("No place chosen. POST /api/panel with a `place` sets one for all plugins.",
             "No place chosen. `panel --place` sets one for all plugins."),
            ("No calendar connected. POST /api/calendars connects one.",
             "No calendar connected. `calendar` connects one."),
            ("No photos yet. POST /api/photos/{id} adds one.", "No photos yet. `photo` adds one."),
            ("More do not fit. POST /api/photos/{id}/{name} with `delete` takes one away.",
             "More do not fit. `photo` with `delete` takes one away."),
            ("POST /api/calendars/change gives it another name.",
             "`calendar` gives it another name."),
        ]:
            self.board.says("POST /api/command", (409, {"error": "needs_setup", "text": text}))
            self.assertEqual(self.refused("needs_setup", "next")["text"], own)

        # An answer can have a text too.
        text = 'POST /api/plugins with {"plugin": "calendar"} adds one.'
        self.board.says("POST /api/command", {"result": "drawing", "text": text})
        self.assertEqual(self.done("next")["text"], "`add calendar` adds one.")

    def test_knows_what_the_board_says(self):
        sources = (ROOT / "crates" / "inkberry" / "src" / "web").rglob("*.rs")
        texts = "".join(path.read_text(encoding="utf-8") for path in sources)
        texts = re.sub(r"\\\n\s*", "", texts)
        for words, own in tool.OWN_WORDS.items():
            self.assertIn(words, texts)
            self.assertNotIn("/api/", own)

    def test_waits_only_while_the_panel_is_busy(self):
        self.sign_in()
        self.board.says("POST /api/command", (409, BUSY), (409, BUSY), {"result": "drawing"})
        self.assertEqual(self.done("next"), {"result": "drawing"})
        self.assertEqual(self.board.bodies("/api/command"), [{"next": True}] * 3)

        for answer in [(409, {**BUSY, "retry_after": 61}),
                       (429, {"error": "too_soon", "text": "Wait.", "retry_after": 1})]:
            self.board.asked.clear()
            self.board.says("POST /api/command", answer, {"result": "drawing"})
            self.refused(answer[1]["error"], "next")
            self.assertEqual(len(self.board.asked), 1)

    def test_pending_is_no_mistake(self):
        self.sign_in()
        self.board.says("POST /api/command", (202, {"result": "pending"}))
        self.assertEqual(self.done("refresh"), {"result": "pending"})

    def test_follows_nobody_elsewhere(self):
        self.sign_in()
        self.board.says("GET /api/status", (302, ""))
        self.refused("not_found", "status")
        self.assertEqual(len(self.board.asked), 1)

    def test_a_file_that_leads_out_of_the_home_counts_for_nothing(self):
        self.sign_in("example.com:80")
        self.refused("not_connected", "status")

    def test_answers_without_json(self):
        self.sign_in()
        page = "<title>Inkberry</title>"
        for answer, error in [((401, page), "too_old"), ((404, ""), "too_old"),
                              ((404, {"error": "no_such_route", "text": "None."}), "too_old"),
                              ((403, page), "wrong_address"), ((200, "a printer"), "not_found"),
                              ((504, ""), "no_answer")]:
            self.board.says("GET /api/status", answer)
            self.refused(error, "status")

    def test_nobody_is_there(self):
        self.sign_in("127.0.0.1:9")
        self.assertIn("button", self.refused("not_found", "status")["text"])
        self.refused("blocked", "status", CODEX_SANDBOX="seatbelt")
        self.refused("not_found", "status", MY_SANDBOX="0")

    def test_a_name_of_the_home_network(self):
        """A Mac waits up to five seconds for an IPv6 address, which no board has to have."""
        port = self.board.address.rpartition(":")[2]
        self.board.says("GET /api/status", STATUS)
        with mock.patch.object(tool.socket, "gethostbyname", return_value="127.0.0.1") as asked:
            answer = tool.request(f"panel.local:{port}", "GET", "/api/status")
        self.assertEqual(answer, STATUS)
        asked.assert_called_once_with("panel.local")
        self.assertEqual(self.board.asked[-1][2]["Host"], f"panel.local:{port}")

    def test_a_proxy_only_on_this_computer(self):
        self.sign_in("192.168.77.77:8080")
        self.board.says("GET http://192.168.77.77:8080/api/status", STATUS)
        proxy = f"http://me:word@{self.board.address}"
        self.assertEqual(self.done("status", http_proxy=proxy), STATUS)
        headers = self.board.asked[0][2]
        self.assertEqual(headers["Host"], "192.168.77.77:8080")
        self.assertEqual(headers["Proxy-Authorization"], "Basic bWU6d29yZA==")

        refusal = (403, "Connection blocked by network allowlist")
        self.board.says("GET http://192.168.77.77:8080/api/status", refusal)
        self.refused("blocked", "status", http_proxy=proxy)

        self.assertIsNone(self.proxy("http://10.1.2.3:3128"))
        self.assertIsNone(self.proxy("socks5h://localhost:1080"))
        self.assertIsNone(self.proxy(proxy, no_proxy="192.168.77.77"))

    def proxy(self, address, **more):
        before = dict(os.environ)
        try:
            os.environ.clear()
            os.environ.update(http_proxy=address, **more)
            return tool.local_proxy("192.168.77.77:8080")
        finally:
            os.environ.clear()
            os.environ.update(before)


class Commands(Case):
    def setUp(self):
        super().setUp()
        self.sign_in()

    def test_what_the_buttons_do(self):
        path = "/api/command"
        self.sends(path, {"next": True}, "next")
        self.sends(path, {"back": True}, "back")
        self.sends(path, {"refresh": True}, "refresh")
        self.sends(path, {"press": "switch"}, "press", "switch")

    def test_notes_and_tasks(self):
        self.sends("/api/note", {"text": "- back at six"}, "note", "- back at six")
        self.sends("/api/note", {"text": None, "id": "n2"}, "note", "--clear", "--id", "n2")
        self.refused("bad_request", "note")
        self.refused("bad_request", "note", "Hello", "--clear")
        path = "/api/tasks"
        self.sends(path, {"add": ["Milk", "Bread"]}, "tasks", "add", "Milk", "Bread")
        self.sends(path, {"done": [17, 18]}, "tasks", "done", "17", "18")
        self.sends(path, {"open": [17], "id": "t"}, "tasks", "open", "17", "--id", "t")
        self.sends(path, {"delete": [17]}, "tasks", "delete", "17")
        self.sends(path, {"order": [18, 17]}, "tasks", "order", "18", "17")
        self.sends(path, {"change": {"17": "Oat milk"}}, "tasks", "change", "17", "Oat milk")
        self.refused("bad_request", "tasks", "done", "Milk")
        self.refused("bad_request", "tasks", "change", "17")

    def test_the_picture(self):
        code = {"error": "code_on_panel", "text": "The panel shows the code."}
        busy = {**STATUS, "drawing": True, "panel": {"refresh_seconds": 1}}
        self.board.says("GET /api/status", busy, STATUS)
        self.board.says("GET /api/picture", (409, BUSY), (409, code), PICTURE)
        answer = self.done("picture", "now.png")
        self.assertEqual(Path(answer["file"]).resolve(), (self.home / "now.png").resolve())
        self.assertEqual((self.home / "now.png").read_bytes(), PICTURE)
        self.refused("exists", "picture", "now.png")

        file = Path(self.done("picture")["file"])
        self.addCleanup(file.unlink)
        self.assertEqual((file.suffix, file.read_bytes()), (".png", PICTURE))

        # Nothing else is on its way, so the code stays.
        self.board.says("GET /api/picture", (409, code))
        self.refused("code_on_panel", "picture", "other.png")
        self.assertFalse((self.home / "other.png").exists())

    def test_the_setup_of_one(self):
        setup = {"schedule": {}, "panel": {}, "plugins": [{"id": "house"}, {"id": "note"}]}
        self.board.says("GET /api/setup", setup)
        self.assertEqual(self.done("setup"), setup)
        self.assertEqual(self.done("setup", "house"), {"id": "house"})
        self.refused("no_such_plugin", "setup", "garden")

    def test_the_schedule(self):
        path = "/api/schedule"
        self.sends(path, {"order": ["a", "b"]}, "schedule", "--order", "a,b")
        self.sends(path, {"change_every_minutes": 0, "by_hand_minutes": 10},
                   "schedule", "--every", "0", "--by-hand", "10")
        self.refused("bad_request", "schedule")

    def test_a_plugin(self):
        path = "/api/plugins/house"
        self.sends(path, {"hours": {"from": "06:00", "to": "10:00", "days": ["mon", "tue"]}},
                   "plugin", "house", "--hours", "06:00-10:00", "--days", "mon,tue")
        self.sends(path, {"hours": {"days": ["sat"]}}, "plugin", "house", "--days", "sat")
        self.sends(path, {"hours": None, "out": False, "rest": True},
                   "plugin", "house", "--always", "--out", "no", "--rest", "yes")
        self.sends(path, {"name": "Attic", "look": "board", "view": "rooms", "units": "metric"},
                   "plugin", "house", "--name", "Attic", "--look", "board", "--view", "rooms",
                   "--units", "metric")
        self.sends(path, {"name": None, "place": None, "units": None},
                   "plugin", "house", "--name", "", "--place", "", "--units", "")
        self.sends(path, {"place": "Lisbon"}, "plugin", "house", "--place", "Lisbon")
        self.sends(path, {"place": {"name": "Lisbon"}},
                   "plugin", "house", "--place", '{"name": "Lisbon"}')
        self.sends(path, {"settings": {"a": "x=y", "b": True, "c": False, "d": ["Club"], "e": "[x"}},
                   "plugin", "house", "--set", "a=x=y", "--set", "b=true", "--set", "c=false",
                   "--set", 'd=["Club"]', "--set", "e=[x")
        self.sends(path, {"trust": {"site": "nas:8006", "fingerprint": PRINT}},
                   "plugin", "house", "--trust", "nas:8006", PRINT)
        for wrong in ["AB:CD", PRINT + ":AB", PRINT.replace(":", "")]:
            answer = self.refused("bad_request", "plugin", "house", "--trust", "nas:8006", wrong)
            self.assertIn("32 pairs", answer["text"])
        self.refused("bad_request", "plugin", "house")
        self.refused("bad_request", "plugin", "house", "--set", "a")
        self.refused("bad_request", "plugin", "house", "--hours", "6")
        self.refused("bad_request", "plugin", "house", "--always", "--days", "sat")
        answer = self.refused("bad_request", "plugin", "house", "--days", "sat,Sunday")
        self.assertIn("--days takes mon,", answer["text"])
        self.sends("/api/plugins/a%2F..%2Fb/delete", {}, "delete", "a/../b")

    def test_keys_stand_in_no_command(self):
        path = "/api/plugins/house"
        self.sends(path, {"secrets": {"api-key": "sesame"}},
                   "plugin", "house", "--secret", "api-key", typed="sesame\n")
        self.sends(path, {"secrets": {"api-key": "one", "token": "two", "old": None}},
                   "plugin", "house", "--secret", "api-key", "--secret", "token",
                   "--forget", "old", typed="two\n", INKBERRY_SECRET_API_KEY="one")
        for typed in ["", "one\ntwo\n"]:
            answer = self.refused("bad_request", "plugin", "house", "--secret", "token", typed=typed)
            self.assertNotIn("two", json.dumps(answer))

    def test_adding(self):
        self.sends("/api/plugins", {"plugin": "weather"}, "add", "weather")
        self.sends("/api/plugins", {"plugin": "weather", "place": "Lisbon", "out": True},
                   "add", "weather", "--place", "Lisbon", "--out", "yes")
        self.refused("bad_request", "add", "weather", "--rest", "yes")

    def test_the_panel(self):
        self.sends("/api/panel", {"language": "en", "units": "metric", "clock": "24",
                                  "place": "Berlin", "rotation": 90, "fast": True, "light": False,
                                  "labels": True, "margins": {"left": 3, "top": 2},
                                  "buttons": {"C": "refresh", "D": "screen.weather"}},
                   "panel", "--lang", "en", "--units", "metric", "--clock", "24", "--place",
                   "Berlin", "--rotation", "90", "--fast", "yes", "--light", "no", "--labels",
                   "yes", "--margin", "left=3", "--margin", "top=2", "--button", "C=refresh",
                   "--button", "D=screen.weather")
        self.refused("bad_request", "panel")
        self.refused("bad_request", "panel", "--margin", "left=wide")

    def test_calendars(self):
        link = "https://club.example/club.ics"
        self.sends("/api/calendars", {"name": "Club", "link": link}, "calendar", "Club", link)
        self.sends("/api/calendars", {"name": "Club", "link": link, "shown_by": ["today"]},
                   "calendar", "Club", link, "--shown-by", "today")
        self.sends("/api/calendars", {"replaces": "Club", "link": link},
                   "calendar", "Club", link, "--replace")
        self.sends("/api/calendars", {"name": "Club", "link": link, "shown_by": []},
                   "calendar", "Club", link, "--shown-by", "")
        connected = {"calendars": [{"name": "Club"}, {"name": "Work"}]}
        self.board.says("GET /api/calendars", connected)
        self.assertEqual(self.done("calendar"), connected)
        self.assertEqual(self.done("calendar", "Work"), {"name": "Work"})
        self.refused("no_such_calendar", "calendar", "Family")

        # A private link opens the calendar without a password.
        self.sends("/api/calendars", {"replaces": "Club", "link": link},
                   "calendar", "Club", "-", "--replace", typed=f"{link}\n")
        self.sends("/api/calendars", {"name": "Club", "link": link},
                   "calendar", "Club", "-", INKBERRY_SECRET_LINK=link)
        self.refused("bad_request", "calendar", "Club", "-")

        problem = "club.example says no. Ask the person for a new link. POST /api/calendars with " \
                  "`replaces` takes it."
        broken = {"calendars": [{"name": "Club", "problem": problem}]}
        self.board.says("GET /api/calendars", broken)
        self.assertIn("`calendar NAME LINK --replace` takes it.",
                      self.done("calendar", "Club")["problem"])

        path = "/api/calendars/change"
        self.sends(path, {"rename": {"name": "Club", "to": "Chess"}},
                   "calendar", "Club", "--rename", "Chess")
        self.sends(path, {"check": "Club"}, "calendar", "Club", "--check")
        self.sends(path, {"disconnect": "Club"}, "calendar", "Club", "--disconnect")
        for words in [["--check"], ["Club", "--check", "--disconnect"], ["Club", link, "--check"],
                      ["Club", "--shown-by", "today"], ["Club", "--region", "DE-BY"],
                      ["Club", "--replace"], ["--replace", "--holidays", "DE"],
                      ["Club", link, "--replace", "--shown-by", "today"],
                      ["Club", "--password"], ["Club", "--user", "mila"]]:
            self.refused("bad_request", "calendar", *words)

    def test_holidays(self):
        path = "/api/calendars"
        self.sends(path, {"holidays": {"country": "JP"}}, "calendar", "--holidays", "JP")
        self.sends(path, {"name": "Free", "shown_by": ["a", "b"], "holidays": {
            "country": "DE", "region": "DE-BY", "school": True,
        }}, "calendar", "Free", "--holidays", "DE", "--region", "DE-BY", "--school", "yes",
                   "--shown-by", "a,b")
        self.sends(path, {"replaces": "Free", "holidays": {"country": "DE", "region": None}},
                   "calendar", "Free", "--holidays", "DE", "--region", "", "--replace")
        regions = [{"id": "DE-BY", "label": "Bavaria"}]
        text = "Ask for the region, and send its `id` as `region`, or `null` for all."
        several = {"error": "several", "text": text, "regions": regions}
        self.board.says(f"POST {path}", (409, several))
        answer = self.refused("several", "calendar", "--holidays", "DE")
        self.assertEqual(answer["regions"], regions)
        self.assertEqual(answer["text"],
                         "Ask for the region, and add --region with its `id`, or --region \"\" for all.")

    def test_the_file_of_a_calendar(self):
        file = self.home / "my club.ics"
        file.write_text("BEGIN:VCALENDAR")
        path = "/api/calendars/file"
        for words, query in [
            ([], ""),
            (["A & B", "--shown-by", "a,b"], "?name=A+%26+B&shown_by=a&shown_by=b"),
            (["Club", "--replace"], "?replaces=Club"),
            (["Club", "--shown-by", ""], "?name=Club&shown_by="),
        ]:
            self.board.says(f"POST {path}{query}", {"result": "saved"})
            self.done("calendar", *words, "--file", "my club.ics")
            _, _, headers, body = self.board.asked[-1]
            mark = headers["Content-Type"].partition("multipart/form-data; boundary=")[2]
            self.assertEqual(body.decode(), (
                f"--{mark}\r\nContent-Disposition: form-data; name=\"calendar\"; "
                f"filename=\"my club.ics\"\r\n\r\nBEGIN:VCALENDAR\r\n--{mark}--\r\n"
            ))
        self.refused("no_such_file", "calendar", "--file", "none.ics")

    def test_calendars_with_a_password(self):
        path = "/api/calendars/account"
        new = ["calendar", "--sign-in", "cloud.example", "--user", "mila"]
        sent = {"sign_in": {"address": "cloud.example", "user": "mila", "password": "sesame"}}
        self.sends(path, sent, *new, typed="sesame\n")
        self.sends(path, sent, *new, INKBERRY_SECRET_PASSWORD="sesame")
        self.sends(path, {"sign_in": {"calendar": "Choir"}}, "calendar", "Choir", "--sign-in")
        self.sends(path, {"sign_in": {"calendar": "Choir", "password": "sesame"}},
                   "calendar", "Choir", "--sign-in", "--password", typed="sesame\n")
        self.board.asked.clear()
        for typed in ["", "one\nsesame\n"]:
            answer = self.refused("bad_request", *new, typed=typed)
            self.assertNotIn("sesame", json.dumps(answer))
        self.refused("bad_request", "calendar", "--sign-in", "--user", "mila", typed="sesame")
        self.refused("bad_request", "calendar", "--sign-in", "cloud.example", typed="sesame")
        self.assertEqual(self.board.asked, [])

        text = "Within 10 minutes send `choose` with this `tried` and the `id` of each."
        found = {"result": "found", "tried": "5f", "calendars": [], "text": text}
        self.board.says(f"POST {path}", found)
        self.assertEqual(self.done(*new, typed="sesame")["text"],
                         "Within 10 minutes run `calendar --choose 5f` with the `id` of each.")
        strange = {"error": "unknown_certificate", "text": "Compare it.", "tried": "5f",
                   "certificate": {"site": "nas:5006", "fingerprint": "AB:CD"}}
        self.board.says(f"POST {path}", (409, strange))
        answer = self.refused("unknown_certificate", *new, typed="sesame")
        self.assertIn("--trust 5f", answer["text"])
        self.assertEqual(answer["certificate"], strange["certificate"])

        self.sends(path, {"trust": {"tried": "5f", "fingerprint": PRINT}},
                   "calendar", "--trust", "5f", PRINT)
        self.refused("bad_request", "calendar", "--trust", "5f", "AB:CD")
        self.sends(path, {"choose": {"tried": "5f"}}, "calendar", "--choose", "5f")
        self.sends(path, {"choose": {"tried": "5f", "calendars": [0, 2], "shown_by": ["today"]}},
                   "calendar", "--choose", "5f", "0", "2", "--shown-by", "today")
        self.refused("bad_request", "calendar", "--choose", "5f", "Choir")

    def test_photos(self):
        photo = self.home / "photo.png"
        photo.write_bytes(PICTURE)
        self.board.says("GET /api/status", STATUS)
        self.board.says("POST /api/photos/pictures", {"result": "saved"})
        self.done("photo", "photo.png")
        self.assertEqual(self.board.asked[-1][3], PICTURE)
        self.board.says("POST /api/photos/other", {"result": "saved"})
        self.done("photo", "photo.png", "--id", "other")

        plugins = [{"id": "a", "plugin": "photos"}, {"id": "b", "plugin": "photos"}]
        self.board.says("GET /api/status", {**STATUS, "plugins": plugins}, {**STATUS, "plugins": []})
        self.refused("several", "photo", "photo.png")
        self.refused("no_such_plugin", "photo", "photo.png")
        self.refused("no_such_file", "photo", "none.png")
        with photo.open("wb") as file:
            file.truncate((6 << 20) + 1)
        self.refused("too_large", "photo", "photo.png", "--id", "a")

    def test_the_photos_that_are_there(self):
        self.board.says("GET /api/status", STATUS)
        photos = {"id": "pictures", "photos": [{"name": "1.png"}]}
        self.board.says("GET /api/photos/pictures", photos)
        self.assertEqual(self.done("photo"), photos)
        path = "/api/photos/pictures/1.png"
        one = ["photo", "--name", "1.png"]
        self.sends(path, {"delete": True}, *one, "--delete")
        self.sends(path, {"fit": "whole"}, *one, "--fit", "whole")
        self.sends(path, {"fit": "hand", "x": 0.5, "y": 0.25, "size": 1.2},
                   *one, "--fit", "0.5,0.25,1.2")
        self.sends("/api/photos/other/..%2F1.png", {"delete": True},
                   "photo", "--name", "../1.png", "--delete", "--id", "other")
        for query, fit in [("", []), ("?fit=fill", ["--fit", "fill"]),
                           ("?fit=hand&x=0.5&y=0.25&size=1.0", ["--fit", "0.5,0.25,1"])]:
            self.board.asked.clear()
            self.board.says(f"GET {path}{query}", PICTURE)
            file = Path(self.done(*one, "--look", *fit)["file"])
            self.addCleanup(file.unlink)
            self.assertEqual(file.read_bytes(), PICTURE)
            self.assertNotIn("POST", [method for method, *_ in self.board.asked])
        self.done(*one, "--look", "seen.png")
        self.assertEqual((self.home / "seen.png").read_bytes(), PICTURE)
        self.refused("exists", *one, "--look", "seen.png")
        for words in [["--name", "1.png"], ["--delete"], ["--fit", "whole"], ["--look"],
                      ["photo.png", "--name", "1.png", "--delete"],
                      ["--name", "1.png", "--delete", "--fit", "whole"],
                      ["--name", "1.png", "--delete", "--look"],
                      ["--name", "1.png", "--fit", "0.5,1"], ["--name", "1.png", "--fit", "round"]]:
            self.refused("bad_request", "photo", *words)

    def test_the_system(self):
        self.board.says("GET /api/system", {"version": "0.3.0"})
        self.assertEqual(self.done("system"), {"version": "0.3.0"})
        self.sends("/api/system", {"do": "restart"}, "system", "restart")
        self.refused("bad_request", "system", "explode")

    def test_mistakes_are_json_too(self):
        for words in [[], ["dance"], ["show"], ["show", "a", "b"], ["status", "--human"],
                      ["schedule", "--every", "often"]]:
            self.refused("bad_request", *words)


class Installing(Case):
    def setUp(self):
        super().setUp()
        self.sign_in()

    def test_the_catalog(self):
        rates = {"id": "rates", "title": "Rates", "about": "Money.", "category": "finance",
                 "author": "Mila", "installed": False, "key": None, "may": []}
        teams = {**rates, "id": "table", "title": "League table", "about": "Football."}
        both = {**rates, "id": "both", "title": "Football rates"}
        broken = {"id": "broken", "problem": "No file."}
        plugins = [rates, teams, both, broken]
        self.board.says("GET /api/catalog", {"store": "here", "plugins": plugins})
        answer = self.done("catalog", "football", "TABLE")
        self.assertEqual(answer, {"store": "here", "plugins": [teams, both]})
        short = self.done("catalog")["plugins"]
        self.assertEqual([its["id"] for its in short], ["rates", "table", "both", "broken"])
        self.assertNotIn("may", short[0])
        self.assertEqual(short[3], broken)

        self.board.says("POST /api/catalog", {"store": "here", "plugins": []})
        self.assertNotIn("text", self.done("catalog", "--now"))
        self.assertEqual(self.board.bodies("/api/catalog")[-1:], [{}])

    def test_an_empty_catalog_says_why(self):
        for store in ["loading", "silent", "newer", "none"]:
            self.board.says("GET /api/catalog", {"store": store, "plugins": []})
            self.assertIn("store", self.done("catalog", "football")["text"])

    def test_what(self):
        path = "/api/install"
        link = "https://github.com/mila-example/inkberry-rates"
        self.sends(path, {"id": "rates"}, "install", "rates")
        self.sends(path, {"link": link}, "install", link)
        self.sends(path, {"update": "rates"}, "install", "rates", "--update")
        self.sends(path, {"agree": "9f2c"}, "install", "rates", "--agree", "9f2c")
        self.refused("no_such_file", "install", "./rates")
        self.sends("/api/uninstall", {"id": "rates"}, "uninstall", "rates")

    def test_waits_until_it_has_been_read(self):
        read = {"result": "read", "plugins": []}
        self.board.says("POST /api/install", (202, {"result": "pending"}))
        self.board.says("GET /api/install", (202, {"result": "pending"}), read)
        self.assertEqual(self.done("install", "rates"), read)
        self.assertEqual(self.done("install"), read)

    def test_a_folder(self):
        folder = self.home / "rates"
        (folder / "locales").mkdir(parents=True)
        (folder / "plugin.toml").write_text('id = "rates"')
        (folder / "locales" / "en.json").write_text("{}")
        (folder / ".env").write_text("KEY=sesame")
        (folder / "linked").symlink_to(folder / ".env")
        path = "/api/install/file"
        self.board.says(f"POST {path}", {"result": "read", "plugins": []})
        self.done("install", "./rates")
        archive = self.file_of(*self.board.asked[-1][2:])
        with zipfile.ZipFile(io.BytesIO(archive)) as archive:
            self.assertEqual(sorted(archive.namelist()),
                             ["rates/locales/en.json", "rates/plugin.toml"])

        (self.home / "rates.zip").write_bytes(b"PK as it is")
        self.done("install", "rates.zip")
        self.assertEqual(self.file_of(*self.board.asked[-1][2:]), b"PK as it is")
        secret = folder / "secret"
        secret.write_text("")
        secret.chmod(0)
        if not os.access(secret, os.R_OK):  # the administrator of a container reads everything
            answer = self.refused("no_such_file", "install", "./rates")
            self.assertIn("secret", answer["text"])
        secret.unlink()
        (folder / "plugin.toml").unlink()
        self.refused("bad_request", "install", "./rates")

    def file_of(self, headers, body):
        mark = re.fullmatch("multipart/form-data; boundary=(.+)", headers["Content-Type"])[1]
        before, head, rest = body.partition(b"\r\n\r\n")
        self.assertIn(b'name="archive"; filename="rates.zip"', before)
        content, end, after = rest.partition(f"\r\n--{mark}--".encode())
        self.assertTrue(head and end)
        return content


class Skill(unittest.TestCase):
    def test_names_every_command(self):
        text = (SKILL / "SKILL.md").read_text(encoding="utf-8")
        for command in tool.COMMANDS:
            self.assertRegex(text, rf"`{command}[ `]", command)
        self.assertLess(len(text.splitlines()), 140)


if __name__ == "__main__":
    unittest.main()
