#!/usr/bin/env python3
"""Checks that the audio chain is set up for bit-perfect playback (S3.2).

    tf-check

Run as the user that owns PipeWire ("takefive"). Prints one line per check
and exits with 1 if any fails. What it checks:

- allowed rates in the PipeWire settings
- the park sink is the default sink
- the DAC (first USB sink, else the first ALSA sink): profile "Pro Audio" for
  USB, no dither, volumes at 1.0
- every playback stream at volume 1.0, Soloist's stream locked
- PipeWire runs for this user only, its data loop (and the one in pibuz)
  with realtime priority
- the DAC's mixer at 0 dB (USB cards)
"""

import json
import os
import pwd
import re
import subprocess
import sys

RATES = [44100, 48000, 88200, 96000, 176400, 192000, 352800, 384000]
PARK = "takefive-park"
failed = False


def check(ok, what, detail=""):
    global failed
    failed |= not ok
    print(f"{'ok  ' if ok else 'FAIL'} {what}{': ' + detail if detail else ''}")


def run(*cmd):
    return subprocess.run(cmd, capture_output=True, text=True).stdout


def props_params(node):
    """The audioconvert properties of a node from its Props params."""
    out = {}
    for p in node["info"].get("params", {}).get("Props", []):
        if isinstance(p.get("params"), list):
            ps = p["params"]
            out.update(dict(zip(ps[0::2], ps[1::2])))
        for k in ("volume", "mute", "channelVolumes", "softVolumes"):
            if k in p:
                out[k] = p[k]
    return out


def unity(pp):
    vols = [pp.get("volume", 1.0)] + pp.get("channelVolumes", []) + pp.get("softVolumes", [])
    return not pp.get("mute", False) and all(v == 1.0 for v in vols)


dump = json.loads(run("pw-dump"))
nodes = [o for o in dump if o["type"] == "PipeWire:Interface:Node" and o.get("info")]
devices = {o["id"]: o for o in dump if o["type"] == "PipeWire:Interface:Device" and o.get("info")}


def name(o):
    return o["info"]["props"].get("node.name", "")


def mclass(o):
    return o["info"]["props"].get("media.class", "")


settings = run("pw-metadata", "-n", "settings", "0", "clock.allowed-rates")
m = re.search(r"value:'\[\s*([\d\s,]+)\]'", settings)
rates = [int(x) for x in re.split(r"[\s,]+", m.group(1).strip())] if m else []
check(rates == RATES, "allowed rates", " ".join(map(str, rates)) or "not set")

default = run("pw-metadata", "0", "default.audio.sink")
check(f'"name":"{PARK}"' in default.replace(" ", ""), "default sink is the park sink")

sinks = [o for o in nodes if mclass(o) == "Audio/Sink" and name(o).startswith("alsa_output")]
dac = next((o for o in sinks if ".usb-" in name(o)), sinks[0] if sinks else None)
if dac is None:
    check(False, "DAC sink present")
else:
    n = name(dac)
    pp = props_params(dac)
    if ".usb-" in n:
        dev = devices.get(dac["info"]["props"].get("device.id"))
        profile = ""
        if dev:
            for p in dev["info"].get("params", {}).get("Profile", []):
                profile = p.get("name", "")
        check(profile == "pro-audio", f"DAC {n} in profile Pro Audio", profile)
    check(pp.get("dither.method") == "none" and pp.get("dither.noise") == 0,
          "DAC without dither", f"{pp.get('dither.method')}, noise {pp.get('dither.noise')}")
    check(unity(pp), "DAC sink volumes at 1.0")

for o in nodes:
    if mclass(o) != "Stream/Output/Audio":
        continue
    pp = props_params(o)
    if "channelVolumes" not in pp:
        continue
    check(unity(pp), f"stream {o['id']} ({name(o)}) volumes at 1.0")
    if name(o) == "spotify":
        locked = o["info"]["props"].get("channelmix.lock-volumes")
        check(locked in (True, "true"), "Soloist's stream volume locked")

# Realtime priority for the audio threads (T2.3.4): PipeWire's data loop,
# and the data loop of PipeWire's client library inside pibuz if pibuz runs.
# pibuz's own writer thread (cpal_alsa_out) stays at normal priority with the
# PipeWire backend: pibuz 2.8.1 promotes only its direct ALSA writer, and its
# cpal is built without audio_thread_priority (docs/upstream/pibuz.md).
for prog, thread in (("pipewire", "data-loop"), ("pibuz", "data-loop")):
    pid = run("pgrep", "-u", str(os.getuid()), "-x", prog).split()
    if not pid:
        continue
    threads = run("ps", "-T", "-o", "cls=,rtprio=,comm=", "-p", pid[0]).splitlines()
    found = [t.split() for t in threads if thread in t]
    if found:
        check(all(t[0] in ("FF", "RR") for t in found), f"{prog} {thread} with realtime priority",
              " ".join(f"{t[0]}/{t[1]}" for t in found))

me = pwd.getpwuid(os.getuid()).pw_name
owners = set(run("ps", "-C", "pipewire", "-o", "user=").split())
check(owners <= {me}, f"PipeWire runs for {me} only", " ".join(sorted(owners)))

for card in sorted(os.listdir("/proc/asound")):
    path = f"/proc/asound/{card}"
    if not re.fullmatch(r"card\d+", card) or not os.path.exists(f"{path}/usbid"):
        continue
    contents = run("amixer", "-c", card[4:], "contents")
    volumes = re.findall(
        r"name='([^']*Playback Volume)'[^\n]*\n\s*; type=INTEGER[^\n]*max=(\d+)[^\n]*\n\s*: values=([\d,]+)",
        contents,
    )
    for ctl, top, values in volumes:
        vals = [int(v) for v in values.split(",")]
        check(all(v == int(top) for v in vals), f"{card} '{ctl.strip()}' at maximum", values)

sys.exit(1 if failed else 0)
