"""Which driver each Waveshare panel has, and how it is called."""

from record import ACEP7, BWR, BWRY, BWY, MONO, SPECTRA6, Panel


def fast(init="init_fast()", show="display"):
    return {"fast": (init, show)}


WAVESHARE = {
    "waveshare-7.3-e": Panel("epd7in3e", SPECTRA6),
    "waveshare-4.0-e": Panel("epd4in0e", SPECTRA6),
    "waveshare-3.6-e": Panel("epd3in6e", SPECTRA6),
    "waveshare-13.3-e": Panel("epd13in3E", SPECTRA6, "Init()"),
    "waveshare-7.3-f": Panel("epd7in3f", ACEP7),
    "waveshare-5.65-f": Panel("epd5in65f", ACEP7),
    "waveshare-4.01-f": Panel("epd4in01f", ACEP7),
    "waveshare-7.5": Panel("epd7in5", MONO),
    "waveshare-7.5-b": Panel("epd7in5bc", BWR),
    "waveshare-7.5-c": Panel("epd7in5bc", BWY),
    "waveshare-5.83": Panel("epd5in83", MONO),
    "waveshare-5.83-b": Panel("epd5in83bc", BWR),
    "waveshare-5.83-c": Panel("epd5in83bc", BWY),
    "waveshare-7.3-g": Panel("epd7in3g", BWRY),
    "waveshare-4.37-g": Panel("epd4in37g", BWRY),
    "waveshare-3.0-g": Panel("epd3in0g", BWRY),
    "waveshare-1.64-g": Panel("epd1in64g", BWRY),
    "waveshare-2.36-g": Panel("epd2in36g", BWRY),
    "waveshare-2.13-g": Panel("epd2in13g", BWRY),
    "waveshare-2.15-g": Panel("epd2in15g", BWRY),
    "waveshare-2.66-g": Panel("epd2in66g", BWRY),
    "waveshare-5.79-g": Panel("epd5in79g", BWRY),
    "waveshare-10.85-g": Panel("epd10in85g", BWRY, "Init()", size=(1360, 480), **fast("Init_Fast()")),
    "waveshare-10.2-g": Panel("epd10in2g", BWRY),
    "waveshare-1.54-g": Panel("epd1in54g", BWRY, **fast("init_Fast()")),
    "waveshare-1.54-g-v2": Panel("epd1in54g_V2", BWRY, **fast("init_Fast()")),
    "waveshare-2.9-g": Panel("epd2in9g", BWRY, **fast()),
    "waveshare-2.13-g-v2": Panel("epd2in13g_V2", BWRY, **fast("init_Fast()")),
    "waveshare-3.5-g": Panel("epd3in5g", BWRY, **fast("init_Fast()")),
    "waveshare-3.5-g-v2": Panel("epd3in5g_V2", BWRY, **fast("init_Fast()")),
    "waveshare-3.7-g": Panel("epd3in7g", BWRY, **fast("init_Fast()")),
    "waveshare-3.97-g": Panel("epd3in97g", BWRY, **fast("init_Fast()")),
    "waveshare-4.2-g": Panel("epd4in2g", BWRY),
    "waveshare-5.83-g": Panel("epd5in83g", BWRY, **fast()),
    "waveshare-7.5-h": Panel("epd7in5h", BWRY),
    "waveshare-7.5-h-v2": Panel("epd7in5h_V2", BWRY, **fast()),
    "waveshare-7.5-v2": Panel(
        "epd7in5_V2", MONO, **fast(), partial=("init_part()", "PARTIAL")
    ),
    "waveshare-7.5-v2-old": Panel("epd7in5_V2_old", MONO, **fast()),
    "waveshare-5.83-v2": Panel("epd5in83_V2", MONO, **fast("init_Fast()", "display_Fast")),
    "waveshare-4.2": Panel("epd4in2", MONO),
    "waveshare-2.7": Panel("epd2in7", MONO),
    "waveshare-2.13-d": Panel("epd2in13d", MONO),
    "waveshare-2.9-d": Panel("epd2in9d", MONO),
    "waveshare-3.52": Panel("epd3in52", MONO, show="display; lut_GC(); refresh()"),
    "waveshare-1.02": Panel("epd1in02", MONO, "Init()"),
    "waveshare-7.5-b-v2": Panel("epd7in5b_V2", BWR, **fast("init_Fast()")),
    "waveshare-7.5-b-v2-old": Panel("epd7in5b_V2_old", BWR),
    "waveshare-5.83-b-v2": Panel("epd5in83b_V2", BWR),
    "waveshare-4.2-b": Panel("epd4in2bc", BWR),
    "waveshare-4.2-c": Panel("epd4in2bc", BWY),
    "waveshare-4.2-b-v2": Panel("epd4in2b_V2", BWR, answer=1),
    "waveshare-4.2-b-v2-old": Panel("epd4in2b_V2_old", BWR),
    "waveshare-4.2-b-v2-uc": Panel("epd4in2b_V2", BWR, answer=0),
    "waveshare-2.13-b": Panel("epd2in13bc", BWR),
    "waveshare-2.13-c": Panel("epd2in13bc", BWY),
    "waveshare-2.13-b-v3": Panel("epd2in13b_V3", BWR),
    "waveshare-2.9-b": Panel("epd2in9bc", BWR),
    "waveshare-2.9-c": Panel("epd2in9bc", BWY),
    "waveshare-2.9-b-v3": Panel("epd2in9b_V3", BWR),
    "waveshare-1.54-c": Panel("epd1in54c", BWY),
    "waveshare-2.7-b": Panel("epd2in7b", BWR),
    "waveshare-1.54-b": Panel("epd1in54b", BWR),
    "waveshare-3.52-b": Panel("epd3in52b", BWR),
    "waveshare-10.85": Panel("epd10in85", MONO),
    "waveshare-13.3-k": Panel("epd13in3k", MONO),
    "waveshare-13.3-b": Panel("epd13in3b", BWR),
    "waveshare-4.26": Panel("epd4in26", MONO, **fast("init_Fast()", "display_Fast")),
    "waveshare-3.97": Panel("epd3in97", MONO, **fast("init_Fast()", "display_Fast")),
    "waveshare-5.0": Panel("epd5in0", MONO, **fast("init_Fast()", "display_Fast")),
    "waveshare-4.2-v2": Panel("epd4in2_V2", MONO, **fast("init_fast(epd.Seconds_1_5S)", "display_Fast")),
    "waveshare-7.5-hd": Panel("epd7in5_HD", MONO),
    "waveshare-7.5-b-hd": Panel("epd7in5b_HD", BWR),
    "waveshare-5.79": Panel("epd5in79", MONO, **fast("init_Fast()", "display_Fast")),
    "waveshare-5.79-b": Panel("epd5in79b", BWR),
    "waveshare-3.7": Panel("epd3in7", MONO, "init(0)", "display_4Gray", "getbuffer_4Gray"),
    "waveshare-2.9-v2": Panel("epd2in9_V2", MONO, **fast("init_Fast()")),
    "waveshare-2.9-v3": Panel("epd2in9_V3", MONO, **fast("init_Fast()", "display_Fast")),
    "waveshare-2.7-v2": Panel("epd2in7_V2", MONO, **fast("init_Fast()", "display_Fast")),
    "waveshare-2.66": Panel("epd2in66", MONO, "init(0)"),
    "waveshare-2.13-v4": Panel("epd2in13_V4", MONO, **fast("init_fast()", "display_fast")),
    "waveshare-2.13-v3": Panel("epd2in13_V3", MONO),
    "waveshare-2.13-v2": Panel("epd2in13_V2", MONO, "init(epd.FULL_UPDATE)"),
    "waveshare-1.54-v2": Panel("epd1in54_V2", MONO, "init(0)"),
    "waveshare-2.9": Panel("epd2in9", MONO, "init(epd.lut_full_update)"),
    "waveshare-2.13": Panel("epd2in13", MONO, "init(epd.lut_full_update)"),
    "waveshare-1.54": Panel("epd1in54", MONO, "init(epd.lut_full_update)"),
    "waveshare-2.9-b-v4": Panel("epd2in9b_V4", BWR, **fast("init_Fast()", "display_Fast")),
    "waveshare-2.7-b-v2": Panel("epd2in7b_V2", BWR),
    "waveshare-2.66-b": Panel("epd2in66b", BWR),
    "waveshare-2.15-b": Panel("epd2in15b", BWR),
    "waveshare-2.13-b-v4": Panel("epd2in13b_V4", BWR),
    "waveshare-1.54-b-v2": Panel("epd1in54b_V2", BWR),
    "waveshare-7.5-e": Panel("epd7in5e", SPECTRA6, repository="7.5inch_e-Paper_E"),
    "waveshare-8.14-e": Panel("epd8in14E", SPECTRA6, "Init()", repository="8.14inch_e-Paper_E"),
    "waveshare-9.7-e": Panel("epd9in7e", SPECTRA6, repository="9.7inch_e-Paper_E"),
    "waveshare-7.09-e": Panel("epd7in09e", SPECTRA6, repository="7.09inch_e-Paper_E"),
    "waveshare-1.54-e": Panel("epd1in54e", SPECTRA6, repository="1.54inch_e-Paper_E"),
    "waveshare-4.26-g": Panel("epd4in26g", BWRY, repository="4.26inch_e-Paper_G", **fast()),
    "waveshare-1.22": Panel("epd1in22", MONO, repository="1.22inch_e-Paper", **fast("init_Fast()", "display_Fast")),
    "waveshare-photopainter-7.3-e": Panel("epd7in3e", SPECTRA6, repository="RPi_Zero_PhotoPainter"),
}


def classic(module, size, **numbers):
    """The module, the colours, the size, the number in the EEPROM and the options of the driver."""
    colors = {"black": MONO, "red": BWR, "yellow": BWY}
    return {
        name: (module, colors[name.split("_")[0]], size, number, {"colour": name.split("_")[0]})
        for name, number in numbers.items()
    }


def named(prefix, panels):
    return {f"{prefix}-{name.replace('_', '-')}": panel for name, panel in panels.items()}


INKY = {
    "inky-impression-7.3-e673": ("inky_e673", SPECTRA6, (800, 480), None, {}),
    "inky-impression-7.3-e673-fast": ("inky_e673", SPECTRA6, (800, 480), None, {"speed": "FAST"}),
    "inky-impression-4-e640": ("inky_e640", SPECTRA6, (600, 400), None, {}),
    "inky-impression-4-e640-fast": ("inky_e640", SPECTRA6, (600, 400), None, {"speed": "FAST"}),
    "inky-impression-13.3-el133uf1": ("inky_el133uf1", SPECTRA6, (1600, 1200), None, {}),
    "inky-impression-13.3-el133uf1-fast": ("inky_el133uf1", SPECTRA6, (1600, 1200), None, {"speed": "FAST"}),
    "inky-impression-7.3-ac073tc1a": ("inky_ac073tc1a", ACEP7, (800, 480), None, {}),
    "inky-impression-5.7-uc8159": ("inky_uc8159", ACEP7, (600, 448), None, {}),
    "inky-impression-4-uc8159": ("inky_uc8159", ACEP7, (640, 400), None, {}),
    "inky-what-jd79668": ("inky_jd79668", BWRY, (400, 300), None, {}),
    "inky-what-ssd2683": ("inky_ssd2683", BWRY, (400, 300), None, {}),
    "inky-phat-red": ("inky", BWR, (212, 104), None, {"colour": "red"}),
    "inky-phat-jd79661": ("inky_jd79661", BWRY, (250, 122), None, {}),
    **named("inky-what-ssd1683", classic("inky_ssd1683", (400, 300), black=17, red=18, yellow=19)),
    **named("inky-what", classic("inky", (400, 300), black=3, red=7, red_ht=6, yellow=2)),
    **named("inky-phat-ssd1608", classic("inky_ssd1608", (250, 122), black=10, red=11, yellow=12)),
    **named("inky-phat", classic("inky", (212, 104), black=4, red_ht=1, yellow=5)),
}
