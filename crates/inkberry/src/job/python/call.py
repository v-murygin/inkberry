import json as _json


# The script gets names of its own, so that none of them replaces one of ours. None: it has no such
# function. Without `arguments` it is not called.
def _call(source, names, function, arguments):
    exec(source, names)
    its = names.get(function)
    if not callable(its):
        return None
    if arguments is None:
        return "null"
    returned = its(*_json.loads(arguments))
    if type(returned).__name__ == "coroutine":
        raise TypeError(f"`{function}` cannot be `async`: write only `def`, and no `await`")
    return _json.dumps(returned, ensure_ascii=False, allow_nan=False)
