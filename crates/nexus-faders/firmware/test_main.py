"""The firmware on a pretend Pico with real electricity: `python test_main.py`, on the PC."""

import builtins
import random
import sys
import time
import types

R = 10_000.0        # the track of a fader
MUX = 90.0          # the multiplexer that is on
now = 0.0           # microseconds
said = []


class Fader:
    def __init__(self, at):
        self.at, self.ground = at, True


def world(pull, faders):
    """Loads the firmware with these faders; `pull`: the pull-down of this Pico, in Ohm."""
    global now
    now = 0.0
    said.clear()
    pads = {}

    class Mem:
        def __setitem__(self, address, bits):
            pad, how = address & ~0x3000, address & 0x3000
            assert pad == 0x4001C004 + 4 * 26 and how in (0x2000, 0x3000)
            pads[pad] = pads.get(pad, 0) | bits if how == 0x2000 else pads.get(pad, 0) & ~bits

    class Pin:
        OUT = 1
        lines = {}

        def __init__(self, n, *_):
            self.n = n

        def value(self, v):
            Pin.lines[self.n] = v

    class Adc:
        def __init__(self, _):
            pass

        def read_u16(self):
            global now
            now += 8
            world.tick(now)
            f = faders[sum(Pin.lines.get(2 + i, 0) << i for i in range(4))]
            up, down = (1 - f.at) * R, f.at * R
            loads = [MUX + pull] if any(pads.values()) else []
            # The current that enters the wiper from above is the one that leaves it.
            leaves = (1 / max(down, 1) if f.ground else 0) + sum(1 / r for r in loads)
            v = 1 / (1 + max(up, 1) * leaves)
            if loads:
                v *= pull / (pull + MUX)
            return max(0, min(65535, int(v * 65535 + random.gauss(0, 40))))

    def sleep(us):
        global now
        now += us
        world.tick(now)

    machine = types.SimpleNamespace(ADC=Adc, Pin=Pin, mem32=Mem())
    clock = types.SimpleNamespace(sleep_us=sleep, sleep_ms=lambda ms: sleep(ms * 1000), sleep=time.sleep)
    poll = types.SimpleNamespace(register=lambda *_: None, poll=lambda _: [])
    chip = types.SimpleNamespace(stdin=None)
    board = types.SimpleNamespace(uname=lambda: types.SimpleNamespace(machine="Raspberry Pi Pico with RP2040"))
    sys_modules = dict(os=board, machine=machine, time=clock, sys=chip, uselect=types.SimpleNamespace(poll=lambda: poll, POLLIN=1))
    real = builtins.__import__
    code = {"__name__": "main", "print": lambda line: said.append((now / 1000, line))}
    code["__builtins__"] = {**vars(builtins), "__import__": lambda n, *a: sys_modules.get(n) or real(n, *a), "open": missing}
    exec(open(__file__.replace("test_main.py", "main.py"), encoding="utf-8").read(), code)
    code["CFG"]["mux"]["num_faders"] = len(faders)
    code["build_channels"]()
    return code


def missing(*_):
    raise OSError


def play(pull, faders, until, script, share=None):
    """`script(ms, faders)` moves the levers. Returns (ms, fader, value)."""
    world.tick = lambda us: script(us / 1000, faders)
    code = world(pull, faders)
    if share:
        code.update(_share=share)
    play.code = code
    while now < until * 1000:
        for channel in code["channels"]:
            code["process_fader"](channel)
        code["time"].sleep_ms(6)
    import json
    lines = [(ms, json.loads(line)) for ms, line in said]
    return [(ms, p["fader"], p["value"]) for ms, p in lines]


def main():
    random.seed(4)
    for pull in (43_000, 50_000, 65_000, 80_000):
        # A contact that goes away, for a moment or for seconds, never moves the fader.
        for at in (0.02, 0.1, 0.3, 0.5, 0.7, 0.85, 0.9):
            for gap in (0.3, 2, 9, 40, 153, 2500):
                def script(ms, f):
                    f[1].ground = not 100 <= ms < 100 + gap
                out = play(pull, [Fader(0.5), Fader(at), Fader(1.0)], 200 + gap, script)
                its = [v for _, n, v in out if n == 1]
                assert max(its) - min(its) <= 0.02, (pull, at, gap, its)
        # With the lever still nothing moves, even if what it learned is wrong.
        for wrong in (0.88, 1, 1.14):
            for at in (0.05, 0.3, 0.5, 0.8):
                def script(ms, f):
                    f[1].ground = not 100 <= ms < 600
                its = [v for _, n, v in play(pull, [Fader(1.0), Fader(at)], 700, script, wrong * R / pull) if n == 1]
                assert max(its) - min(its) <= 0.02, (pull, wrong, at, its)
        # It learns by itself from the contacts lost with the lever still.
        def script(ms, f):
            f[1].ground = ms < 100 or ms % 200 < 100
        play(pull, [Fader(1.0), Fader(0.45)], 1600, script)
        assert abs(play.code["_share"] * pull / R - 1) < 0.05, (pull, play.code["_share"])
        # Without contact it still follows the hand.
        for start, end in ((0.2, 0.75), (0.8, 0.1), (0.4, 0.0), (0.5, 1.0)):
            def script(ms, f):
                f[1].at = start + (end - start) * min(1, max(0, ms - 400) / 300)
                f[1].ground = not 390 <= ms < 1000
            out = [(ms, v) for ms, n, v in play(pull, [Fader(0.5), Fader(start)], 1200, script, R / pull) if n == 1]
            for ms in range(420, 990, 5):
                shown = [v for at, v in out if at <= ms][-1]
                true = start + (end - start) * min(1, max(0, ms - 400) / 300)
                assert abs(shown - true) <= 0.13, (pull, start, end, ms, shown, true)
        # Many short ones, one after the other, while the lever moves.
        def script(ms, f):
            f[1].at = 0.2 + min(ms, 1000) / 2000
            f[1].ground = random.random() > 0.3 if random.random() < 0.02 else f[1].ground
        out = play(pull, [Fader(0.5), Fader(0.2)], 1200, script)
        assert max(v for _, n, v in out if n == 1) <= 0.72, out
        # The hand goes to the top and stays: it's believed at once, also when it's fast.
        for lasts in (30, 100, 500, 3000):
            def script(ms, f):
                f[0].at = min(1.0, 0.1 + max(0, ms - 50) / lasts)
            out = play(pull, [Fader(0.1), Fader(0.5)], 100 + lasts, script)
            top = next(ms for ms, n, v in out if n == 0 and v == 1.0)
            assert top <= 50 + lasts * 0.9 + 20, (pull, lasts, top)
        # Every position arrives where it is: the check doesn't touch the readings.
        for i in range(0, 101, 4):
            out = play(pull, [Fader(i / 100), Fader(1.0)], 60, lambda ms, f: None)
            first, second = ([v for _, n, v in out if n == k][-1] for k in (0, 1))
            assert abs(first - i / 100) <= 0.03 and second == 1.0, (i, first, second)
    print("ok")


main()
