"""Records what Waveshare's drivers tell the 7.3" E and the 7.5" V2.

    python3 -I record_waveshare.py <waveshare_epd> epd7in3e init > waveshare-7.3-e.txt
    python3 -I record_waveshare.py <waveshare_epd> epd7in5_V2 init > waveshare-7.5-v2-normal.txt
    python3 -I record_waveshare.py <waveshare_epd> epd7in5_V2 init_fast > waveshare-7.5-v2-fast.txt
    python3 -I record_waveshare.py <waveshare_epd> epd7in5_V2 init_part > waveshare-7.5-v2-partial.txt

<waveshare_epd> is the folder RaspberryPi_JetsonNano/python/lib/waveshare_epd of
https://github.com/waveshareteam/e-Paper, revision d28b3c4cfc78eef1c6cd6e6e3013654e449d2864.
These files of it are used, each with the text of the MIT licence in its head. Nothing of them is
copied here. SHA-256:

    epd7in3e.py    8fcb4d2c0d9e30444463ec93854d7ae270548167042c698a018ed6c61cb3add6
    epd7in5_V2.py  fafc41091c47d2ea367c3e85d84dca437e42370451cae5f5424b72b4614b55f2
    epdconfig.py   e53e361f5061b3a62ca143001e20afc530593035556addd57ecd4dbf815ec9f3

Pins, bus, clock and pictures are stand-ins. BUSY always says ready, so every wait shows as one line.
The pictures repeat black, white, yellow, red, blue, green on the 7.3" E, and four black pixels and
four white ones on the 7.5" V2.
"""

import importlib.util
import logging  # loaded before the clock is replaced
import sys
from types import ModuleType, SimpleNamespace

COLORS = [(0, 0, 0), (255, 255, 255), (255, 255, 0), (255, 0, 0), (0, 0, 255), (0, 255, 0)]
WIDTH, HEIGHT = 800, 480


class Recorder:
    """Stands for the pins, the bus and the clock."""

    def __init__(self):
        self.names = {}
        self.pins = {}
        self.sent = []
        self.reset = None

    def flush(self):
        if self.sent:
            command, *data = self.sent
            print(f"{command:02x}", *([short(data)] if data else []))
            self.sent = []

    def set(self, pin, value):
        name = self.names[pin]
        self.pins[name] = value
        if name == "PWR":
            self.flush()
            print("power", "on" if value else "off")
        elif name == "RST" and not value:
            self.reset = ["reset"]

    def busy(self):
        self.flush()
        print("ready")
        return 1

    def sleep(self, seconds):
        self.flush()
        ms = round(seconds * 1000)
        if self.reset is None:
            print("pause", ms)
            return
        self.reset.append(ms)
        if len(self.reset) == 3:
            print(*self.reset)
            self.reset = None

    def write(self, values):
        if not self.pins["DC"]:
            self.flush()
            assert len(values) == 1, "a command is one byte"
        else:
            assert self.sent, "data follows a command"
        self.sent += [value & 0xFF for value in values]  # as spidev does


def short(data):
    """A picture as the bytes that it repeats."""
    if len(data) <= 100:
        return " ".join(f"{byte:02x}" for byte in data)
    repeated = next(n for n in range(1, 9) if data[n:] == data[:-n])
    return f"<{len(data)} bytes of {short(data[:repeated])}>"


class Picture:
    """What the drivers use of a picture of PIL."""

    size = (WIDTH, HEIGHT)

    def __init__(self, data=None):
        self.data = data

    def convert(self, mode):
        # One bit for a pixel, the left one first, 1 for white.
        return Picture(bytes([0b00001111]) * (WIDTH * HEIGHT // 8)) if mode == "1" else self

    def putpalette(self, values):
        self.palette = [tuple(values[i : i + 3]) for i in range(0, len(values), 3)]

    def quantize(self, palette):
        numbers = [palette.palette.index(color) for color in COLORS]
        return Picture(bytes(numbers) * (WIDTH * HEIGHT // len(numbers)))

    def tobytes(self, kind):
        assert kind == "raw"
        return self.data


def load(folder, name, recorder):
    def pin(number):
        return SimpleNamespace(
            on=lambda: recorder.set(number, 1), off=lambda: recorder.set(number, 0)
        )

    class Busy:
        def __init__(self, number, pull_up):
            pass

        value = property(lambda _: recorder.busy())

    write = recorder.write
    bus = SimpleNamespace(open=lambda *_: None, close=recorder.flush, writebytes=write, writebytes2=write)
    board = SimpleNamespace(communicate=lambda: ("Raspberry", None))
    pil = ModuleType("PIL")
    pil.Image = SimpleNamespace(new=lambda *_: Picture())
    stand_ins = {
        "PIL": pil,
        "gpiozero": SimpleNamespace(LED=pin, Button=Busy),
        "spidev": SimpleNamespace(SpiDev=lambda: bus),
        "subprocess": SimpleNamespace(PIPE=None, Popen=lambda *_, **__: board),
        "time": recorder,
    }
    package = ModuleType("waveshare_epd")
    package.__path__ = [folder]
    sys.modules.update(stand_ins, waveshare_epd=package)
    config = importlib.import_module("waveshare_epd.epdconfig")
    for pin_name in ["RST", "DC", "CS", "BUSY", "PWR"]:
        recorder.names[getattr(config, pin_name + "_PIN")] = pin_name
    return importlib.import_module("waveshare_epd." + name), recorder.names, bus


def main(folder, name, init):
    recorder = Recorder()
    driver, pins, bus = load(folder, name, recorder)
    print(f"# Recorded by record_waveshare.py from Waveshare's {name}.py and epdconfig.py, revision")
    print(f"# d28b3c4cfc78eef1c6cd6e6e3013654e449d2864 (MIT licence text in the files): {init},")
    print("# display and sleep.")
    print("# reset: ms low, ms high; ready: until BUSY says so; pause: ms; the rest: a command and its")
    print("# data, in hex")
    print("pins", *(f"{name} {pin}" for pin, name in pins.items()))
    panel = driver.EPD()
    getattr(panel, init)()
    picture = panel.getbuffer(Picture())
    if init == "init_part":
        panel.display_Partial(picture, 0, 0, WIDTH, HEIGHT)
    else:
        panel.display(picture)
    panel.sleep()
    recorder.flush()
    print("spi", bus.max_speed_hz, "mode", bus.mode)


main(*sys.argv[1:])
