# What a script finds beside the language when it asks: `fetch`, whose answers are like those of
# `requests`. `_ask`, `_text`, `_bytes` and `_start` come from `python.rs`.
import json as _json
import re as _re
from urllib.parse import quote as _quote, urlencode as _urlencode


class _Headers:
    def __init__(self, pairs):
        self._all = dict(pairs)

    def __getitem__(self, name):
        return self._all[name.lower()]

    def __contains__(self, name):
        return name.lower() in self._all

    def get(self, name, default=None):
        return self._all.get(name.lower(), default)

    def items(self):
        return self._all.items()


class _Answer:
    def __init__(self, status, url, headers, body=None, picture=None):
        self.status = status
        self.ok = 200 <= status < 300
        self.url = url
        self.headers = _Headers(headers)
        self._body = body
        self._picture = picture

    def _place(self):
        if self._body is None:
            raise TypeError("the answer is a picture: use `picture()`")
        return self._body

    @property
    def text(self):
        return _text(self._place())

    @property
    def content(self):
        return _bytes(self._place())

    def json(self):
        text = self.text
        try:
            return _json.loads(text)
        except ValueError:
            start = _json.dumps(_start(text), ensure_ascii=False)
        raise ValueError("the answer is no JSON: " + start)

    # A name for `<img src>`. The program keeps the picture itself.
    def picture(self):
        if self._picture is None:
            kind = self.headers.get("content-type", "of no known type")
            raise TypeError(f"the answer is no JPEG or PNG: status {self.status}, {kind}")
        return self._picture


# Leaves out None, also in lists, like `requests`.
def _form(given):
    pairs = []
    for name, value in given.items() if isinstance(given, dict) else given:
        is_one = isinstance(value, (str, bytes)) or not hasattr(value, "__iter__")
        pairs += [(name, one) for one in ([value] if is_one else value) if one is not None]
    return _urlencode(pairs)


def fetch(url, method=None, headers=None, params=None, json=None, data=None):
    url = _quote(str(url).strip().split("#")[0], safe="%/:?[]@!$&'()*+,;=~")
    if not _re.match(r"https?://[^/?@]+([/?]|$)", url, _re.IGNORECASE):
        raise ValueError(f"not an http or https address: {url}")
    if params:
        query = _form(params)
        if query:
            url += ("&" if "?" in url else "?") + query
    given = (headers or {}).items()
    headers = {str(name).lower(): str(value).strip() for name, value in given if value is not None}
    if json is not None:
        data = _json.dumps(json, ensure_ascii=False, allow_nan=False)
        headers.setdefault("content-type", "application/json")
    elif isinstance(data, (dict, list, tuple)):
        data = _form(data)
        headers.setdefault("content-type", "application/x-www-form-urlencoded")
    if isinstance(data, str):
        data = data.encode()
    if data is not None and not isinstance(data, bytes):
        raise TypeError("fetch: `data` is a text, bytes or a dict; for JSON use `json`")
    method = str(method or ("GET" if data is None else "POST")).upper()
    if data is not None and method in ("GET", "HEAD"):
        raise TypeError(f"fetch: {method} cannot have a body")
    answer = _json.loads(_ask(url, method, _json.dumps(list(headers.items())), data))
    if "failed" in answer:
        raise OSError(answer["failed"])
    return _Answer(**answer)
