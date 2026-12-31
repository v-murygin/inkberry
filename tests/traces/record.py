"""Records what the makers' drivers tell their panels.

    python3 -I record.py waveshare <repositories> <folder for the traces>
    python3 -I record.py inky <inky-2.8.0> <folder for the traces>

It needs Pillow and NumPy, and one of:

    <repositories>  a folder with those of `REVISIONS` from https://github.com/waveshareteam
    <inky-2.8.0>    the source archive of inky 2.8.0 on PyPI

Nothing of the drivers is copied here. Pins, bus and clock are stand-ins, and nobody waits. The picture
is made of random numbers in the colours of the panel, the same ones in every run and in the tests.

A trace has one line for each step:

    pins RST 17 ...        the numbers of the pins
    spi 4000000            the speed of the bus
    power on               the supply of the panel
    reset 2 20             ms low, ms high
    pause 20               ms
    ready high             until BUSY has this level; a number after it is a limit in ms
    06 17 17               a command and its data, in hex
    second 10 ...          the same for the second controller; `both` is for both of them
    10 <48000 bytes, crc32 0a1b2c3d>
"""

import importlib
import importlib.util
import logging  # loaded before the clock is replaced
import os
import re
import sys
import warnings
import zlib
from pathlib import Path
from types import ModuleType, SimpleNamespace
from unittest.mock import MagicMock

import numpy
from PIL import Image

#: Waveshare's repositories on GitHub, and what was read of them. The first has nearly all panels.
REVISIONS = {
    "e-Paper": "d28b3c4cfc78eef1c6cd6e6e3013654e449d2864",
    "1.22inch_e-Paper": "70485c78dfae86cc578258532738778a18043ea0",
    "1.54inch_e-Paper_E": "c47e06cfe0e156e765216183837ad49ad8538c02",
    "4.26inch_e-Paper_G": "0f0bc77494d768b1ee3a7aaa16cc4068681b0c56",
    "7.09inch_e-Paper_E": "16a49b40e0bb141b058ba9fde546f2cf185b381a",
    "7.5inch_e-Paper_E": "71c0e67865b35c1a3deb12ac6797eb600afe10ca",
    "8.14inch_e-Paper_E": "54edebdb509ccee6f7a1d12a851085a387b64a3c",
    "9.7inch_e-Paper_E": "0a0581a2c9e7d186a64bb679179a91e316b2f1a8",
    "RPi_Zero_PhotoPainter": "d47d28d715d9dd9ff9e40a9a1019b9568bcbb867",
}
#: The longest data that a trace shows in full. Waveforms are shorter, pictures longer.
LONGEST = 256

BLACK, WHITE, YELLOW, RED = (0, 0, 0), (255, 255, 255), (255, 255, 0), (255, 0, 0)
BLUE, GREEN, ORANGE = (0, 0, 255), (0, 255, 0), (255, 128, 0)
MONO = [BLACK, WHITE]
BWR = [BLACK, WHITE, RED]
BWY = [BLACK, WHITE, YELLOW]
BWRY = [BLACK, WHITE, YELLOW, RED]
SPECTRA6 = [BLACK, WHITE, YELLOW, RED, BLUE, GREEN]
ACEP7 = [*SPECTRA6, ORANGE]


def picture(colors, width, height):
    """Random numbers as indexes of the colours."""
    state, pixels = 1, bytearray()
    for _ in range(width * height):
        state = (state * 1103515245 + 12345) % 2**31
        pixels.append((state >> 16) % len(colors))
    return bytes(pixels)


def rgb(pixels, colors, width, height):
    data = b"".join(bytes(colors[pixel]) for pixel in pixels)
    return Image.frombytes("RGB", (width, height), data)


def ink(pixels, index, width, height):
    """Black where the picture has this colour, white everywhere else."""
    data = bytes(0 if pixel == index else 255 for pixel in pixels)
    return Image.frombytes("L", (width, height), data)


#: The oldest drivers name the place of every row, which the controller finds by itself.
ROWS = r"4e 00\n4f 00 00\n(ready low\n)?24 .*(\n4e 00\n4f .. ..\n(ready low\n)?24 .*)+"


def whole_picture(rows):
    data = re.findall(r"^24 (.*)", rows[0], re.M)
    return f"4e 00\n4f 00 00\n{rows[1] or ''}24 " + short(bytes.fromhex(" ".join(data)))


class Recorder:
    """Stands for the pins, the bus and the clock."""

    def __init__(self):
        self.lines = []
        self.pins = {}
        self.sent = None
        self.level = 1
        self.asks = False
        self.hz = None
        # The 13.3" E has no wire that tells commands from data: a command is what comes first.
        self.selected = False

    def flush(self):
        if self.sent:
            chips, command, data = self.sent
            self.sent = None
            self.add(" ".join([*chips, f"{command:02x}", *([short(data)] if data else [])]))

    def add(self, line):
        self.flush()
        self.lines.append(line)

    def set(self, name, value):
        value = int(bool(value))
        if name in ("PWR", "RST") and self.pins.get(name) != value:
            self.add(f"{name} {value}")
            self.asks = False
        self.selected |= name in ("CS", "CS2") and value == 0 and self.pins.get(name) != 0
        self.pins[name] = value

    def busy(self):
        """The driver goes on at the first or the second reading. It must have wanted that level."""
        self.flush()
        while self.lines and self.lines[-1] == "71":  # a question that only BUSY answers
            self.lines.pop()
        if self.asks:
            self.level = 1 - self.level
            while not self.lines.pop().startswith("ready"):
                pass
        self.asks = True
        self.lines.append(f"ready {['low', 'high'][self.level]}")
        return self.level

    def sleep(self, seconds):
        self.add(f"pause {round(seconds * 1000)}")

    def chips(self):
        first, second = self.pins.get("CS", 0), self.pins.get("CS2")
        if second is None:
            assert not first
            return []
        if self.sent and self.sent[0] == ["both"] and self.pins.get("DC") and not first:
            return ["both"]
        assert not (first and second), "nobody listens"
        return [] if second else ["both"] if not first else ["second"]

    def write(self, values):
        values = [int(value) & 0xFF for value in values]
        is_data = self.pins.get("DC", not self.selected)
        self.selected = False
        if is_data:
            assert self.sent and self.sent[0] == self.chips(), "data follows a command"
            self.sent[2].extend(values)
            return
        assert len(values) == 1, "a command is one byte"
        self.flush()
        if values != [0x71]:
            self.asks = False
        self.sent = (self.chips(), values[0], bytearray())

    def first(self, values):
        """For a driver with a bus for each controller."""
        self.pins.update(CS=0, CS2=1)
        self.write(values)

    def second(self, values):
        """What goes to both goes to the first one before."""
        is_data, again = self.pins["DC"], self.sent and self.sent[0] != ["second"]
        if again and not is_data and self.sent[1:] == ([], values[0], bytearray())[1:]:
            self.sent[0].append("both")
        elif not (is_data and again):
            self.pins.update(CS=1, CS2=0)
            self.write(values)

    def steps(self):
        """Resets as one line, and no pause of nothing."""
        self.flush()
        lines, steps = [line for line in self.lines if line != "pause 0"], []
        lines = re.sub(ROWS, whole_picture, "\n".join(lines)).split("\n")
        while lines:
            line = lines.pop(0)
            if line == "RST 0":
                low = high = 0
                if "RST 1" not in lines:
                    steps.append("reset held")
                    continue
                while lines[0].startswith("pause "):
                    low += int(lines.pop(0)[6:])
                assert lines.pop(0) == "RST 1"
                while lines and lines[0].startswith("pause "):
                    high += int(lines.pop(0)[6:])
                steps.append(f"reset {low} {high}")
            elif line != "RST 1":
                steps.append({"PWR 1": "power on", "PWR 0": "power off"}.get(line, line))
        return steps


RAW = {}


def short(data):
    if len(data) > LONGEST:
        RAW[f"{zlib.crc32(data):08x}"] = bytes(data)
        return f"<{len(data)} bytes, crc32 {zlib.crc32(data):08x}>"
    return " ".join(f"{byte:02x}" for byte in data)


def save(folder, name, about, pins, recorder):
    with open(os.path.join(folder, name + ".txt"), "w") as file:
        print(f"# Recorded by record.py from {about}", file=file)
        print("pins", *(f"{pin} {number}" for pin, number in pins.items()), file=file)
        print("spi", recorder.hz, file=file)
        print(*recorder.steps(), sep="\n", file=file)


# ---------------------------------------------------------------------------------- Waveshare


class Panel:
    """How the driver of a panel is used."""

    def __init__(self, driver, colors, init="init()", show="display", buffer="getbuffer", answer=None, size=None, repository="e-Paper", **modes):
        self.driver, self.colors, self.init, self.show = driver, colors, init, show
        self.modes = modes
        self.buffer, self.answer, self.size, self.repository = buffer, answer, size, repository


def modes(panel):
    yield "", panel.init, panel.show
    for name, (init, show) in panel.modes.items():
        yield "-" + name, init, show


def record_waveshare(root, folder, name, panel, init, show):
    recorder = Recorder()
    # Newer panels have a folder of their own.
    root = Path(root) / panel.repository
    [path, *_] = sorted(root.rglob(panel.driver + ".py"), key=lambda path: "Separate" in str(path))
    about = f"Waveshare's {panel.driver}.py: {init}, {show} and sleep.\n# {path.relative_to(root)}\n"
    has_licence = "Permission is hereby granted, free of charge" in path.read_text()
    path = path.parent
    config = open(os.path.join(path, "epdconfig.py")).read()
    found = dict(re.findall(r"^ *(?:EPD_)?(\w+)_PIN *= *(\d+)", config, re.M))
    pins = {"RST": found["RST"], "DC": found["DC"], "CS": found.get("CS_M") or found["CS"]}
    pins |= {"CS2": found["CS_S"]} if "CS_S" in found else {}
    pins |= {"BUSY": found["BUSY"], "PWR": found["PWR"]}
    names = {int(number): pin for pin, number in pins.items()}
    speeds = re.findall(r"max_speed_hz *= *(\d+)", config)
    recorder.hz = speeds[0] if speeds else "unknown"  # the drivers with a library of their own

    def start(cleanup=False):
        recorder.set("PWR", 1)
        recorder.set("RST", 1)
        return 0

    def end(cleanup=False):
        recorder.set("PWR", 0)

    stand_in = ModuleType("epdconfig")
    for pin in re.findall(r"^ *(\w+_PIN) *= *\d+", config, re.M):
        setattr(stand_in, pin, int(re.search(rf"^ *{pin} *= *(\d+)", config, re.M)[1]))
    stand_in.digital_write = lambda pin, value: recorder.set(names[pin], value)
    stand_in.digital_read = lambda pin: recorder.busy()
    stand_in.delay_ms = lambda ms: recorder.sleep(ms / 1000)
    stand_in.SPI = SimpleNamespace(writebytes2=recorder.write)
    one = lambda data: recorder.write([data] if isinstance(data, int) else data)
    stand_in.spi_writebyte = stand_in.DEV_SPI_write = one
    stand_in.spi_writebyte2 = lambda data, length=None: recorder.write(data[:length])
    if "spi_writebyte_M" in config or "spi_writebyte_0" in config or "spi_writebyte_m" in config:  # the bus selects the controller, and nobody sets these pins
        names[int(found["CS_M"])], names[int(found["CS_S"])] = "unused", "unused"
    stand_in.spi_writebyte_M = stand_in.spi_writebyte2_M = recorder.first
    stand_in.spi_writebyte_S = stand_in.spi_writebyte2_S = recorder.second
    stand_in.spi_writebyte_0 = stand_in.spi_writebyte2_0 = recorder.first
    stand_in.spi_writebyte_1 = stand_in.spi_writebyte2_1 = recorder.second
    listed = lambda data, length=None: [data] if isinstance(data, int) else data[:length]
    stand_in.spi_writebyte_m = stand_in.spi_writebyte2_m = lambda *data: recorder.first(listed(*data))
    stand_in.spi_writebyte_s = stand_in.spi_writebyte2_s = lambda *data: recorder.second(listed(*data))
    stand_in.spi_writebyte_all = stand_in.spi_writebyte2_all = lambda *data: (
        recorder.first(listed(*data)), recorder.second(listed(*data))
    )
    # The 4.2" B V2 asks its panel which controller it has.
    stand_in.DEV_SPI_read = lambda: panel.answer
    stand_in.module_init, stand_in.module_exit = start, end
    package = ModuleType("waveshare_epd")
    package.__path__ = [path]
    package.epdconfig = stand_in
    clock = SimpleNamespace(sleep=recorder.sleep)
    replaced = {"waveshare_epd": package, "waveshare_epd.epdconfig": stand_in}
    # Some load what they do not use.
    unused = ["RPi", "RPi.GPIO", "distutils", "distutils.command", "distutils.command.build_scripts"]
    replaced |= {name: MagicMock() for name in unused}
    before = dict(sys.modules)
    sys.modules.update(replaced, epdconfig=stand_in, time=clock)
    try:
        spec = importlib.util.spec_from_file_location(
            "waveshare_epd." + panel.driver, os.path.join(path, panel.driver + ".py")
        )
        driver = importlib.util.module_from_spec(spec)
        driver.logger = logging.getLogger()  # one forgets it
        spec.loader.exec_module(driver)
        epd = driver.EPD()
        recorder.pins.setdefault("CS", 1)
        if "CS2" in pins:
            recorder.pins.update(CS=1, CS2=1)
        width, height = panel.size or sorted([epd.width, epd.height], reverse=True)  # as a viewer sees it
        global SIZE
        SIZE = (width, height)
        pixels = picture(panel.colors, width, height)
        buffer = getattr(epd, panel.buffer)
        if panel.colors in (BWR, BWY):
            pictures = [buffer(ink(pixels, index, width, height)) for index in (0, 2)]
        else:
            pictures = [buffer(rgb(pixels, panel.colors, width, height))]
        eval("epd." + init, {"epd": epd})
        for step in show.split("; "):
            if step == "PARTIAL":  # all of the screen
                epd.display_Partial(*pictures, 0, 0, width, height)
            elif "(" in step:
                eval("epd." + step, {"epd": epd})
            else:
                getattr(epd, step)(*pictures)
        (epd.Sleep if hasattr(epd, "Sleep") else epd.sleep)()
    finally:
        sys.modules.clear()
        sys.modules.update(before)
    about += f"# in github.com/waveshareteam/{panel.repository}, revision {REVISIONS[panel.repository]}\n"
    about += f"# ({'text of the MIT licence in the file' if has_licence else 'Apache License 2.0'})"
    save(folder, name, about, pins, recorder)


def waveshare(root, folder, only=()):
    from panels import WAVESHARE

    for name, panel in WAVESHARE.items():
        if only and name not in only:
            continue
        for mode, init, show in modes(panel):
            try:
                record_waveshare(root, folder, name + mode, panel, init, show)
            except Exception as error:
                print(name + mode, type(error).__name__, error, file=sys.stderr)


# ----------------------------------------------------------------------------------- Pimoroni


def record_inky(root, folder, name, module, colors, size, number, options):
    recorder = Recorder()
    limits = [False]
    inactive, active = 0, 1

    def get_value(pin):
        level = recorder.busy()
        limits[0] = True
        return level

    def sleep(seconds):
        # Without an answer the driver waits for as long as the panel may take.
        if limits[0] and recorder.lines[-1] == "ready high":
            recorder.lines[-1] += f" {round(seconds * 1000)}"
        else:
            recorder.sleep(seconds)
        limits[0] = False

    def set_value(pin, value):
        limits[0] = False
        recorder.set(pin, value)

    def wait_for_edge(lines, pin, timeout):
        """The controllers of these panels are busy while BUSY is high."""
        assert recorder.lines.pop() == "ready high"
        recorder.level = 0
        recorder.lines.append("ready low")
        return True

    bus = SimpleNamespace(open=lambda *_: None, xfer3=recorder.write, xfer=recorder.write, max_speed_hz=None)
    pins = SimpleNamespace(get_value=get_value, set_value=set_value)
    line = SimpleNamespace(
        Bias=None, Direction=None, Edge=None, Value=SimpleNamespace(ACTIVE=active, INACTIVE=inactive)
    )
    written = number and SimpleNamespace(
        width=size[0], height=size[1], display_variant=number, get_color=lambda: options["colour"]
    )
    package, eeprom = ModuleType("inky"), ModuleType("inky.eeprom")
    package.__path__ = [os.path.join(root, "inky")]
    package.eeprom = eeprom
    eeprom.read_eeprom = lambda i2c_bus=None: written
    stand_ins = {
        "inky": package,
        "inky.eeprom": eeprom,
        "gpiod": MagicMock(),
        "gpiod.line": line,
        "gpiodevice": SimpleNamespace(wait_for_edge=wait_for_edge),
        "time": SimpleNamespace(sleep=sleep, monotonic=lambda: 0),
    }
    before = dict(sys.modules)
    sys.modules.update(stand_ins)
    try:
        driver = importlib.import_module("inky." + module)
        numbers = {"RST": driver.RESET_PIN, "DC": driver.DC_PIN}
        names = {"reset_pin": "RST", "dc_pin": "DC", "busy_pin": "BUSY"}
        if hasattr(driver, "CS1_PIN"):
            numbers |= {"CS": driver.CS0_PIN, "CS2": driver.CS1_PIN}
            names |= {"cs_pin_0": "CS", "cs_pin_1": "CS2"}
        else:
            numbers["CS"] = getattr(driver, "CS_PIN", None) or driver.CS0_PIN
            names["cs_pin"] = "CS"
        numbers["BUSY"] = driver.BUSY_PIN
        speed = options.pop("speed", None)
        options = options | ({"speed": getattr(driver.Inky, speed)} if speed else {})
        panel = driver.Inky(resolution=size, gpio=pins, spi_bus=bus, **names, **options)
        if "CS2" in numbers:
            panel.cs0_pin, panel.cs1_pin = "CS", "CS2"
        recorder.pins.update(RST=1, CS=1, **({"CS2": 1} if "CS2" in numbers else {}))
        native = [getattr(panel, color, None) for color in NAMES]
        if native[0] is None:
            native = [driver.BLACK, driver.WHITE, driver.YELLOW, driver.RED]
        if len(colors) == 6:  # as `set_image` does, which only wants pictures of its own
            native = [0, 1, 2, 3, 5, 6]
        indexes = [native[ALL.index(color)] for color in colors]
        pixels = numpy.array([indexes[pixel] for pixel in picture(colors, *size)], dtype=numpy.uint8)
        pixels = pixels.reshape((size[1], size[0]))
        if hasattr(panel, "_offset") or getattr(panel, "offset_y", 0):
            canvas = numpy.full(panel.buf.shape, native[1], dtype=numpy.uint8)
            x, y = panel.offset_x, panel.offset_y
            canvas[y : y + size[1], x : x + size[0]] = pixels
            pixels = canvas
        panel.buf = pixels
        panel.show()
    finally:
        sys.modules.clear()
        sys.modules.update(before)
    recorder.hz = bus.max_speed_hz
    about = f"Pimoroni's inky 2.8.0, inky/{module}.py (MIT)"
    save(folder, name, about, numbers, recorder)


NAMES = ["BLACK", "WHITE", "YELLOW", "RED", "BLUE", "GREEN", "ORANGE"]
ALL = ACEP7


def inky(root, folder, only=()):
    from panels import INKY

    for name, panel in INKY.items():
        if only and name not in only:
            continue
        try:
            record_inky(root, folder, name, *panel)
        except Exception as error:
            print(name, type(error).__name__, error, file=sys.stderr)


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    logging.disable()
    warnings.simplefilter("ignore")
    {"waveshare": waveshare, "inky": inky}[sys.argv[1]](*sys.argv[2:4], sys.argv[4:])
