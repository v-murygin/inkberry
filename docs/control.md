# Control the panel from a program

For people who write programs, such as a tool for an AI assistant or a script at home. It uses the same board and the same sign-in as the [pages on the phone](phone.md), with JSON in place of pages. This page has every address that there is.

## Rules

- The address is that of the pages, such as `http://inkberry.local:8080`, and only in the network at home.
- **Each POST needs the header `Origin`** with exactly this address, such as `Origin: http://inkberry.local:8080`. Without it the answer is 403, as for a page of another website.
- **The access** is the sign-in of a computer. Send it as a cookie: `Cookie: inkberry=ACCESS`. It stands in the list under Settings, Phones and computers, and ends when somebody removes it there. Whoever has it can change everything.
- Bodies and answers are JSON. A field that an address does not know is refused.

An error has a status of 400 or more and says what to do:

```json
{"error": "too_soon", "text": "Ask again in 42 seconds.", "retry_after": 42}
```

`error` is a word for programs, `text` is for people and can change. `retry_after` is there only if the same request can go well after so many seconds.

| Status | `error` | |
|---|---|---|
| 400 | `bad_request` | the body is no JSON, or has wrong fields |
| 401 | `no_access` | the cookie is missing, or the access was removed |
| 404 | `no_such_route` | there is no such address, or not with this method |
| 403, 413, 504 | | without JSON: a wrong `Host` or `Origin`, a body that is too large, no answer in time |

## Connect

**`POST /api/connect`** has the panel show a code of 8 digits. It needs no access.

```json
{}
```
```json
{"result": "asked", "seconds": 15}
```

The code is on the panel after about so many seconds. `{"result": "shown"}`: one that counts is there already. Errors: `too_soon` (429), `no_panel` (503).

**`POST /api/access`** gives the access for these digits. It needs none either. A space between the digits does no harm. `name` is that of the computer and may be left out.

```json
{"code": "4839 2071", "name": "mac-mini"}
```
```json
{"access": "5f0c…64 hex digits…", "name": "mac-mini (AI)"}
```

`name` in the answer is what stands in the list of phones and computers. A code counts once and for 10 minutes. Errors: `wrong_code` (401), which after five tries becomes `code_over` (401): ask for a new code then; `no_panel` (503). Fewer or more than 8 digits are a `wrong_code` too, but no try.
