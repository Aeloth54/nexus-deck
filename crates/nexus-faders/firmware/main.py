"""
NEXUS DECK: firmware for the Raspberry Pi Pico (MicroPython), which reads the faders.

It sends the plain linear value of the potentiometer, with no "curve correction".

What happens to every fader:
  1. read_raw_adc: throwaway reads (they charge the sample and hold: 50 kOhm pots are a high
     impedance source for the RP2040's ADC), then a trimmed mean of many samples.
  2. adaptive IIR filter: alpha depends on the speed; it snaps only at the physical ends or on a
     sudden pull.
  3. LINEAR map: (raw - adc_min) / (adc_max - adc_min), clamped, with a 2% dead zone.
  4. hysteresis: a value is sent only if it changes by at least 0.8%.

Modes: direct pins GP26/27/28 (3 at most) or a CD74HC4067 multiplexer (4-16).
The configuration is in `fader_config.json` on the flash. Default: multiplexer, 5 faders.

Serial commands from the PC (one line of JSON each, ending with \n):
  {"cmd": "ping"}                            -> {"res": "pong", ...}
  {"cmd": "info"}                            -> "init" packet
  {"cmd": "get_config"}                      -> {"type": "config", "config": {...}}
  {"cmd": "set_mode", "mode": "multiplexer"} -> "direct" | "multiplexer"
  {"cmd": "set_num_faders", "count": 5}
  {"cmd": "set_direct_pins", "pins": [28,27,26]}
  {"cmd": "set_mux_pins", "sig": 26, "s0": 2, "s1": 3, "s2": 4, "s3": 5}
  {"cmd": "calibrate", "adc_min": 400, "adc_max": 65100}   -> explicit ends
  {"cmd": "calibrate_start"} ... move the faders end to end ... {"cmd": "calibrate_stop"}
  {"cmd": "save"}
Every configuration command saves to flash and sends the "init" packet again.
"""

import machine
import time
import json
import sys
import uselect

CONFIG_FILE = "fader_config.json"
FW_VERSION = "4.2"

DIRECT_ADC_PINS = (26, 27, 28)     # the only ADC inputs of the RP2040 for pots (GP29 = VSYS)

DEFAULTS = {
    # Default: multiplexer (5 faders on a CD74HC4067, SIG on GP26).
    # For direct pins: {"cmd":"set_mode","mode":"direct"}.
    "mode": "multiplexer",
    "direct_pins": [28],
    "mux": {"num_faders": 5, "sig": 26, "s0": 2, "s1": 3, "s2": 4, "s3": 5},
    "adc_min": 400,
    "adc_max": 65100,
    "fader_cal": {},   # {"<fader_id>": [cal_min, cal_max]} — per channel (guided calibration)
}

# ── Reading and filter ────────────────────────────────
HYSTERESIS = 0.008           # smallest change worth sending (0.8% of the travel)
NUM_SAMPLES = 14                  # samples per reading
MIN_SPAN = 20000                  # calibration: travel needed for a fader to count as moved (~30%)
TRIM = 2                          # samples dropped on each side (glitch rejection)
DUMMY_READS = 3                   # throwaway reads: they charge the S/H before measuring
SAMPLE_GAP_US = 12                # gap between samples (high impedance source)
MUX_SETTLE_US = 60                # settling after the CD74HC4067 switches
LOOP_SLEEP_MS = 6                 # ~130 Hz with 5 faders on the multiplexer
END_DEADZONE = 0.02              # within 2% of the ends -> exactly 0.0 / 1.0
HW_FLOOR = 250                   # reading <= this -> physical end (snap)
HW_CEIL = 65350                  # reading >= this -> physical end (snap)
SNAP_DIFF = 3000                 # movement > this in one loop -> sudden pull (snap)


# ══════════════════════════════════════════════════════════════════
# Saved configuration
# ══════════════════════════════════════════════════════════════════
def _merge_defaults(d):
    out = {}
    for k, v in DEFAULTS.items():
        if isinstance(v, dict):
            m = dict(v)
            if isinstance(d.get(k), dict):
                m.update(d[k])
            out[k] = m
        else:
            out[k] = d.get(k, v)
    return out


def load_cfg():
    try:
        with open(CONFIG_FILE) as f:
            return _merge_defaults(json.load(f))
    except Exception:
        return _merge_defaults({})


def save_cfg(cfg):
    try:
        with open(CONFIG_FILE, "w") as f:
            json.dump(cfg, f)
        return True
    except Exception:
        return False


CFG = load_cfg()


# ══════════════════════════════════════════════════════════════════
# Fader channels
# ══════════════════════════════════════════════════════════════════
class FaderChannel:
    def __init__(self, fader_id, pin_num=None, adc_obj=None):
        self.id = fader_id
        self.pin = pin_num          # None => channel on the multiplexer
        self.adc = adc_obj
        self.filtered_adc = None
        self.last_sent_val = -1.0
        # Its own calibration if there is one (calibrate_stop/calibrate save it by id),
        # otherwise the common pair, also used for a new fader or one never
        # calibrated by itself.
        cal = CFG.get("fader_cal", {}).get(str(fader_id))
        if cal and len(cal) == 2 and cal[1] > cal[0]:
            self.cal_min, self.cal_max = cal[0], cal[1]
        else:
            self.cal_min = CFG["adc_min"]
            self.cal_max = CFG["adc_max"]


_calibrating = False

channels = []
_mux_adc = None
_mux_sel = []                       # [s0, s1, s2, s3] as machine.Pin


def build_channels():
    """Builds `channels` from CFG, at start and at every configuration command."""
    global channels, _mux_adc, _mux_sel
    channels = []
    _mux_sel = []

    if CFG["mode"] == "multiplexer":
        m = CFG["mux"]
        _mux_adc = machine.ADC(machine.Pin(int(m["sig"])))
        _mux_sel = [machine.Pin(int(m[k]), machine.Pin.OUT) for k in ("s0", "s1", "s2", "s3")]
        n = max(1, min(16, int(m.get("num_faders", 5))))
        for i in range(n):
            channels.append(FaderChannel(i, pin_num=None, adc_obj=_mux_adc))
    else:
        pins = [p for p in CFG["direct_pins"] if int(p) in DIRECT_ADC_PINS][:3]
        if not pins:
            pins = [28]
        for i, p in enumerate(pins):
            channels.append(FaderChannel(i, pin_num=int(p), adc_obj=machine.ADC(machine.Pin(int(p)))))


def select_mux_channel(ch):
    _mux_sel[0].value(ch & 1)
    _mux_sel[1].value((ch >> 1) & 1)
    _mux_sel[2].value((ch >> 2) & 1)
    _mux_sel[3].value((ch >> 3) & 1)
    time.sleep_us(MUX_SETTLE_US)


# ══════════════════════════════════════════════════════════════════
# Reading and filter
# ══════════════════════════════════════════════════════════════════
def read_raw_adc(fader_obj):
    if fader_obj.pin is None:       # channel on the multiplexer
        select_mux_channel(fader_obj.id)
    adc = fader_obj.adc
    for _ in range(DUMMY_READS):
        adc.read_u16()
        time.sleep_us(SAMPLE_GAP_US)
    samples = []
    for _ in range(NUM_SAMPLES):
        samples.append(adc.read_u16())
        time.sleep_us(SAMPLE_GAP_US)
    samples.sort()
    trimmed = samples[TRIM:-TRIM]
    return sum(trimmed) / len(trimmed)


def process_fader(fader_obj):
    raw = read_raw_adc(fader_obj)
    if fader_obj.filtered_adc is None:
        fader_obj.filtered_adc = raw

    # The range is followed ONLY during the guided calibration.
    if _calibrating:
        if 30 < raw < fader_obj.cal_min:
            fader_obj.cal_min = int(raw)
        if 30 < raw < 65505 and raw > fader_obj.cal_max:
            fader_obj.cal_max = int(raw)

    span = fader_obj.cal_max - fader_obj.cal_min
    if span <= 0:
        span = 1

    diff = abs(raw - fader_obj.filtered_adc)

    if raw <= HW_FLOOR or raw >= HW_CEIL or diff > SNAP_DIFF:
        fader_obj.filtered_adc = raw
    else:
        if diff > 900:
            alpha = 0.80
        elif diff > 300:
            alpha = 0.45
        else:
            alpha = 0.25
        fader_obj.filtered_adc = (fader_obj.filtered_adc * (1.0 - alpha)) + (raw * alpha)

    cur_val = (fader_obj.filtered_adc - fader_obj.cal_min) / span
    cur_val = max(0.0, min(1.0, cur_val))

    if cur_val <= END_DEADZONE:
        cur_val = 0.0
    elif cur_val >= 1.0 - END_DEADZONE:
        cur_val = 1.0
    cur_val = round(cur_val, 3)

    delta_sent = abs(cur_val - fader_obj.last_sent_val)
    is_endpoint = (cur_val == 0.0 and fader_obj.last_sent_val != 0.0) or \
                  (cur_val == 1.0 and fader_obj.last_sent_val != 1.0)
    if delta_sent >= HYSTERESIS or is_endpoint:
        fader_obj.last_sent_val = cur_val
        pin_info = fader_obj.pin if fader_obj.pin is not None else "null"
        print('{"fader": %d, "pin": %s, "value": %.3f}' % (fader_obj.id, pin_info, cur_val))


# ══════════════════════════════════════════════════════════════════
# Serial protocol (never blocks)
# ══════════════════════════════════════════════════════════════════
_spoll = uselect.poll()
_spoll.register(sys.stdin, uselect.POLLIN)
_rx = ""


def send_hello():
    print(json.dumps({
        "type": "init",
        "device": "NexusPico",
        "fw": FW_VERSION,
        "mode": CFG["mode"],
        "count": len(channels),
        "max_direct": 3,
        "pins": [c.pin for c in channels],
    }))


def send_config():
    print(json.dumps({"type": "config", "config": CFG}))


def _apply_and_report(changed):
    if changed:
        save_cfg(CFG)
        build_channels()
    send_hello()


def handle_command(cmd):
    global _calibrating
    c = cmd.get("cmd")

    if c == "ping":
        print('{"res": "pong", "device": "NexusPico", "fw": "%s"}' % FW_VERSION)

    elif c == "info":
        send_hello()

    elif c == "get_config":
        send_config()

    elif c == "set_mode":
        mode = cmd.get("mode")
        if mode in ("direct", "multiplexer") and mode != CFG["mode"]:
            CFG["mode"] = mode
            _apply_and_report(True)
        else:
            send_hello()

    elif c == "set_num_faders":
        n = max(1, min(16, int(cmd.get("count", 5))))
        if CFG["mode"] == "multiplexer":
            CFG["mux"]["num_faders"] = n
        else:
            order = [28, 27, 26]
            CFG["direct_pins"] = order[:min(n, 3)]
        _apply_and_report(True)

    elif c == "set_direct_pins":
        pins = [int(p) for p in cmd.get("pins", []) if int(p) in DIRECT_ADC_PINS][:3]
        if pins:
            CFG["direct_pins"] = pins
            CFG["mode"] = "direct"
            _apply_and_report(True)

    elif c == "set_mux_pins":
        for k in ("sig", "s0", "s1", "s2", "s3"):
            if k in cmd:
                CFG["mux"][k] = int(cmd[k])
        _apply_and_report(True)

    elif c == "calibrate":
        if "adc_min" in cmd:
            CFG["adc_min"] = int(cmd["adc_min"])
        if "adc_max" in cmd:
            CFG["adc_max"] = int(cmd["adc_max"])
        fc = CFG.setdefault("fader_cal", {})
        for ch in channels:
            ch.cal_min = CFG["adc_min"]
            ch.cal_max = CFG["adc_max"]
            fc[str(ch.id)] = [ch.cal_min, ch.cal_max]   # also replaces an earlier guided calibration
        save_cfg(CFG)
        send_hello()

    elif c == "calibrate_start":
        _calibrating = True
        for ch in channels:
            ch.cal_min = 65505
            ch.cal_max = 0
        print('{"type": "calibrating", "active": true}')

    elif c == "calibrate_stop":
        _calibrating = False
        fc = CFG.setdefault("fader_cal", {})
        c_min, c_max = 65535, 0
        for ch in channels:
            if ch.cal_max - ch.cal_min < MIN_SPAN:
                # Still, or barely moved: noise is not travel. The earlier calibration stays.
                old = fc.get(str(ch.id))
                if old and len(old) == 2 and old[1] > old[0]:
                    ch.cal_min, ch.cal_max = old
                else:
                    ch.cal_min, ch.cal_max = CFG["adc_min"], CFG["adc_max"]
                continue
            ch.cal_min = max(0, ch.cal_min + 120)       # a little margin at the ends
            ch.cal_max = min(65535, ch.cal_max - 120)
            # Saved per channel: different faders don't all reach the same raw value at the ends,
            # not even two of the same model. With one common range, a fader with a shorter
            # travel would no longer reach exactly 0% and 100%.
            fc[str(ch.id)] = [ch.cal_min, ch.cal_max]
            c_min = min(c_min, ch.cal_min)
            c_max = max(c_max, ch.cal_max)
        if c_max > c_min:
            CFG["adc_min"], CFG["adc_max"] = c_min, c_max   # only for a future fader never calibrated
        save_cfg(CFG)
        print('{"type": "calibrating", "active": false}')
        send_hello()

    elif c == "reset_calibration":
        CFG["adc_min"], CFG["adc_max"] = DEFAULTS["adc_min"], DEFAULTS["adc_max"]
        CFG["fader_cal"] = {}
        for ch in channels:
            ch.cal_min = CFG["adc_min"]
            ch.cal_max = CFG["adc_max"]
        save_cfg(CFG)
        send_hello()

    elif c == "save":
        save_cfg(CFG)
        send_hello()


def check_serial_in():
    global _rx
    while _spoll.poll(0):
        try:
            ch = sys.stdin.read(1)
            if not ch:
                break
            if ch in ("\n", "\r"):
                line = _rx.strip()
                _rx = ""
                if line:
                    try:
                        handle_command(json.loads(line))
                    except Exception:
                        pass
            else:
                _rx += ch
                if len(_rx) > 300:
                    _rx = ""
        except Exception:
            _rx = ""


# ══════════════════════════════════════════════════════════════════
# Main loop
# ══════════════════════════════════════════════════════════════════
def main():
    time.sleep(0.2)
    build_channels()
    send_hello()
    err_reported = False
    while True:
        check_serial_in()
        for ch in channels:
            try:
                process_fader(ch)
            except Exception as e:
                if not err_reported:
                    err_reported = True
                    try:
                        print('{"type": "error", "where": "process_fader", "msg": "%s"}' % e)
                    except Exception:
                        pass
        time.sleep_ms(LOOP_SLEEP_MS)


if __name__ == "__main__":
    main()
