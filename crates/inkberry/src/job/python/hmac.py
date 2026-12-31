import hashlib


def digest(key, msg, digest):
    return new(key, msg, digest).digest()


def new(key, msg=None, digestmod=""):
    return HMAC(key, msg, digestmod)


def compare_digest(a, b):
    if isinstance(a, str) != isinstance(b, str):
        raise TypeError("a text and bytes are never the same: use `hexdigest()` or `encode()`")
    return a == b


class HMAC:
    def __init__(self, key, msg=None, digestmod=""):
        if not digestmod:
            raise TypeError("Missing required argument 'digestmod'.")
        if not isinstance(key, bytes):
            raise TypeError(f"key: expected bytes, but got {type(key).__name__}: use `encode()`")
        self._make = (lambda data=b"": hashlib.new(digestmod, data)) if isinstance(digestmod, str) else digestmod
        block = self._make().block_size
        if len(key) > block:
            key = self._make(key).digest()
        key = key + bytes(block - len(key))
        self._outer = bytes([byte ^ 0x5C for byte in key])
        self._data = bytes([byte ^ 0x36 for byte in key])
        if msg is not None:
            self.update(msg)

    def update(self, msg):
        if isinstance(msg, str):
            raise TypeError("Strings must be encoded before hashing: use `encode()`")
        self._data = self._data + msg

    def digest(self):
        return self._make(self._outer + self._make(self._data).digest()).digest()

    def hexdigest(self):
        return self.digest().hex()
