#!/usr/bin/env python3
"""Probe what reaches the stand-in DAC while some source plays (risk test R2).

Without the original samples a bit-for-bit comparison is impossible, but the
effective bit depth tells a lot: a 16-bit track that passes PipeWire unchanged
arrives with the lower 16 of 32 bits zero, a 24-bit track with the lower 8.
Software volume, resampling or dither set those bits.

    probe.py [--seconds 5]

Prints the loopback's hw_params, the effective bit depth of a recording, and
volume and rate of the sink and the playing streams. Run as the user that
owns PipeWire, while something plays.

On a real DAC (no loopback, as on the Pi) there is nothing to record: it then
prints the hw_params of the USB card ($PROBE_CARD, or the first card with a
usbid) and the PipeWire side only.
"""

import argparse
import glob
import json
import os
import subprocess
import sys
import tempfile

import numpy as np

LOOPBACK = "/proc/asound/Loopback/pcm0p/sub0/hw_params"


def usb_params():
    """hw_params path of the USB DAC: $PROBE_CARD or the first card with a usbid."""
    if os.environ.get("PROBE_CARD"):
        return f"/proc/asound/{os.environ['PROBE_CARD']}/pcm0p/sub0/hw_params"
    for card in sorted(glob.glob("/proc/asound/card[0-9]*")):
        if os.path.exists(os.path.join(card, "usbid")):
            return os.path.join(card, "pcm0p/sub0/hw_params")
    return None


def hw_params(path):
    with open(path) as f:
        text = f.read().strip()
    if text == "closed":
        return None
    return dict(line.split(": ", 1) for line in text.splitlines() if ": " in line)


def effective_bits(samples):
    """32 minus the fewest trailing zero bits over all non-zero samples."""
    nz = samples[samples != 0].astype(np.int64) & 0xFFFFFFFF
    if nz.size == 0:
        return None
    lowest = nz & -nz  # isolates the lowest set bit
    return 32 - int(np.log2(lowest.min()))


def nodes():
    dump = json.loads(subprocess.run(["pw-dump"], capture_output=True, text=True).stdout)
    for obj in dump:
        if obj.get("type") != "PipeWire:Interface:Node":
            continue
        info = obj.get("info", {})
        props = info.get("props", {})
        cls = props.get("media.class", "")
        if cls not in ("Audio/Sink", "Stream/Output/Audio"):
            continue
        params = info.get("params", {}).get("Props", [{}])
        p = params[0] if params else {}
        fmt = info.get("params", {}).get("Format", [{}])
        f = fmt[0] if fmt else {}
        yield {
            "id": obj["id"],
            "class": cls,
            "name": props.get("node.name") or props.get("application.name"),
            "state": info.get("state"),
            "rate": f.get("rate"),
            "format": f.get("format"),
            "volume": p.get("volume"),
            "channelVolumes": p.get("channelVolumes"),
            "softVolumes": p.get("softVolumes"),
            "mute": p.get("mute"),
        }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seconds", type=int, default=5)
    args = ap.parse_args()

    loopback = os.path.exists(LOOPBACK)
    path = LOOPBACK if loopback else usb_params()
    if path is None:
        print("no loopback and no USB DAC found")
        return 2
    hw = hw_params(path)
    if hw is None:
        print(f"nothing plays: {path} is closed")
        return 2
    rate = int(hw["rate"].split()[0])
    print(f"{'loopback' if loopback else path}: {hw['format']} {rate} Hz, period {hw['period_size']}")
    if not loopback:
        for n in nodes():
            print(
                f"{n['class']:20} {n['id']:>4} {n['state']:9} {n['rate']} {n['format']} "
                f"vol={n['volume']} ch={n['channelVolumes']} soft={n['softVolumes']} "
                f"mute={n['mute']}  {n['name']}"
            )
        return 0

    tmp = tempfile.mkdtemp(prefix="probe-")
    left, right = os.path.join(tmp, "l.raw"), os.path.join(tmp, "r.raw")
    subprocess.run(
        ["arecord", "-q", "-I", "-D", "hw:Loopback,1,0", "-f", hw["format"],
         "-r", str(rate), "-c", "2", "-d", str(args.seconds), left, right],
        check=True,
    )
    got = np.concatenate([np.fromfile(left, "<i4"), np.fromfile(right, "<i4")])
    bits = effective_bits(got)
    peak = np.abs(got.astype(np.int64)).max() / 2**31 if got.size else 0
    print(f"recording: {got.size // 2} frames, peak {peak:.4f} FS, effective bits {bits}")

    for n in nodes():
        print(
            f"{n['class']:20} {n['id']:>4} {n['state']:9} {n['rate']} {n['format']} "
            f"vol={n['volume']} ch={n['channelVolumes']} soft={n['softVolumes']} "
            f"mute={n['mute']}  {n['name']}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
