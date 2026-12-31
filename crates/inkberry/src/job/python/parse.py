import re
from collections import namedtuple

_SAFE = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_.-~"

SplitResult = namedtuple("SplitResult", "scheme netloc path query fragment")
ParseResult = namedtuple("ParseResult", "scheme netloc path params query fragment")


def quote(string, safe="/"):
    if not isinstance(string, (str, bytes)):
        raise TypeError(f"quote() expected a text or bytes, not {type(string).__name__}")
    data = string.encode() if isinstance(string, str) else string
    allowed = {ord(sign) for sign in _SAFE + safe if sign < "\x80"}
    return "".join([chr(byte) if byte in allowed else f"%{byte:02X}" for byte in data])


def quote_plus(string, safe=""):
    return quote(string, safe + " ").replace(" ", "+")


def unquote(string):
    def decode(found):
        return bytes.fromhex(found.group().replace("%", "")).decode("utf-8", "replace")

    return re.sub("(?:%[0-9a-fA-F]{2})+", decode, string)


def unquote_plus(string):
    return unquote(string.replace("+", " "))


def _values(value):
    if not isinstance(value, (str, bytes)):
        try:
            len(value)
            return value
        except TypeError:
            pass
    return [value]


def urlencode(query, doseq=False, safe="", quote_via=quote_plus):
    def text(value):
        return quote_via(value if isinstance(value, bytes) else str(value), safe)

    pairs = []
    for name, value in query.items() if isinstance(query, dict) else query:
        for one in _values(value) if doseq else [value]:
            pairs.append(text(name) + "=" + text(one))
    return "&".join(pairs)


def urlsplit(url):
    url = re.sub("[\t\r\n]", "", re.sub("^[\x00-\x20]+", "", url))
    # The pattern of RFC 3986, appendix B.
    found = re.match(r"(?:([a-zA-Z][a-zA-Z0-9+.-]*):)?(?://([^/?#]*))?([^?#]*)(?:\?([^#]*))?(?:#(.*))?", url)
    scheme, netloc, path, query, fragment = [part or "" for part in found.groups()]
    return SplitResult(scheme.lower(), netloc, path, query, fragment)


def urlparse(url):
    parts = urlsplit(url)
    return ParseResult(parts.scheme, parts.netloc, parts.path, "", parts.query, parts.fragment)


def parse_qsl(query, keep_blank_values=False):
    pairs = []
    for part in query.split("&"):
        name, _, value = part.partition("=")
        if part and (value or keep_blank_values):
            pairs.append((unquote_plus(name), unquote_plus(value)))
    return pairs


def parse_qs(query, keep_blank_values=False):
    values = {}
    for name, value in parse_qsl(query, keep_blank_values):
        values.setdefault(name, []).append(value)
    return values
