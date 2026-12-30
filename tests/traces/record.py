"""Records what Pimoroni's driver tells an Inky Impression 7.3" (E673).

    python3 -I record.py <inky-2.8.0>/inky/inky_e673.py NORMAL > inky-e673-normal.txt
    python3 -I record.py <inky-2.8.0>/inky/inky_e673.py FAST > inky-e673-fast.txt

The driver is in the source archive of inky 2.8.0 on PyPI, SHA-256
dc80a72ae0396d8c64c9a68000a43cd828382674b794cd52e4929c094b3f9020. Nothing of it is copied here.
Pins, bus and clock are stand-ins. BUSY always says ready, so every wait shows as its pause.
"""

import importlib.util
import sys
from types import SimpleNamespace
from unittest.mock import MagicMock

BUSY, CS, DC, RESET = "busy", "cs", "dc", "reset"
PICTURE = [0x11] * (800 * 480 // 2)


class Recorder:
    """Stands for the pins, the bus and the clock."""

    def __init__(self):
        self.pins = {}
        self.sent = []
        self.pauses = None

    def set_value(self, pin, value):
        self.pins[pin] = value
        if pin == CS and value and self.sent:
            print(*self.sent)
            self.sent = []
        if pin == RESET and not value:
            self.pauses = ["reset"]

    def get_value(self, pin):
        assert pin == BUSY
        self.pauses = ["ready"]
        return 1

    def sleep(self, seconds):
        self.pauses.append(round(seconds * 1000))
        if len(self.pauses) == (3 if self.pauses[0] == "reset" else 2):
            print(*self.pauses)

    def xfer3(self, values):
        assert not self.pins[CS]
        assert self.pins[DC] == bool(self.sent), "the first byte is the command, the rest is data"
        if values is PICTURE:
            self.sent.append(f"<{len(values)} bytes>")
        else:
            self.sent += [f"{value:02x}" for value in values]


def load(path, recorder):
    for name in ["gpiod", "gpiodevice", "numpy", "PIL", "inky"]:
        sys.modules[name] = MagicMock()
    line = SimpleNamespace(Bias=None, Direction=None, Value=SimpleNamespace(ACTIVE=1, INACTIVE=0))
    sys.modules["gpiod.line"] = line
    sys.modules["time"] = recorder
    spec = importlib.util.spec_from_file_location("inky.inky_e673", path)
    driver = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(driver)
    return driver.Inky


def main(path, speed):
    recorder = Recorder()
    inky = load(path, recorder)
    pins = dict(cs_pin=CS, dc_pin=DC, reset_pin=RESET, busy_pin=BUSY)
    panel = inky(**pins, gpio=recorder, spi_bus=recorder, speed=getattr(inky, speed))
    # Leaves out only the opening of the bus.
    panel._gpio_setup = True
    print("# Recorded by record.py from Pimoroni's inky 2.8.0, inky/inky_e673.py (MIT), speed", speed)
    print("# reset: ms low, ms high; ready: ms at most; the rest: a command and its data, in hex")
    panel._update(PICTURE)


main(*sys.argv[1:])
