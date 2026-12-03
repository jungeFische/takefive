#!/usr/bin/env python3
"""Check that audio passes PipeWire unchanged (risk test R2).

Plays pseudo-random noise of a given rate and bit depth the way pibuz does
(F32 into the ALSA device "pipewire"), records it bit for bit from the other
side of the ALSA loopback and compares. Run as the user that owns PipeWire.

    bitcheck.py --rate 96000 --bits 24 [--seconds 3] [--force-rate]

--force-rate sets clock.force-rate like pibuz does instead of relying on
default.clock.allowed-rates. --move-to SINK moves the stream there through the
default metadata (target.object), the way the takefive core routes the active
source when new streams start in a silent park sink. Exit status 0 means
bit-exact.
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time

import numpy as np

PLAYBACK_PARAMS = "/proc/asound/Loopback/pcm0p/sub0/hw_params"
LEAD_IN = 3.0  # seconds of other noise before the test signal: rate switch, arecord start


def noise(rate, bits, seconds, seed):
    """Interleaved stereo integers spanning the full range of the bit depth."""
    rng = np.random.default_rng(seed)
    top = 2 ** (bits - 1) - 1
    return rng.integers(-top, top + 1, size=int(rate * seconds) * 2, dtype=np.int64)


def playback_params(rate, timeout=2.5):
    """Wait until the loopback's playback side runs at the given rate.

    Returns its hw_params and the seconds since it opened, or the last
    hw_params seen if the rate does not come within the timeout.
    """
    hw, opened, end = None, None, time.time() + 5.0
    while time.time() < end:
        with open(PLAYBACK_PARAMS) as f:
            text = f.read().strip()
        if text != "closed":
            hw = dict(line.split(": ", 1) for line in text.splitlines() if ": " in line)
            opened = opened or time.time()
            if int(hw["rate"].split()[0]) == rate:
                return hw, time.time() - opened
            if time.time() - opened > timeout:
                break
        time.sleep(0.02)
    return hw, None


def stream_node(pid, timeout=3.0):
    """Id of the PipeWire output stream of the process pid, once it exists."""
    end = time.time() + timeout
    while time.time() < end:
        dump = json.loads(
            subprocess.run(["pw-dump"], capture_output=True, text=True, timeout=5).stdout
        )
        # The process id is a property of the client; the node points to it.
        clients = {
            obj["id"] for obj in dump
            if obj.get("type") == "PipeWire:Interface:Client"
            and str(obj.get("info", {}).get("props", {}).get("application.process.id")) == str(pid)
        }
        for obj in dump:
            props = obj.get("info", {}).get("props", {})
            if (props.get("media.class") == "Stream/Output/Audio"
                    and props.get("client.id") in clients):
                return obj["id"]
        time.sleep(0.05)
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rate", type=int, required=True)
    ap.add_argument("--bits", type=int, choices=(16, 24), required=True)
    ap.add_argument("--seconds", type=float, default=3.0)
    ap.add_argument("--force-rate", action="store_true")
    ap.add_argument("--move-to", metavar="SINK")
    args = ap.parse_args()

    scale = 2 ** (args.bits - 1)
    lead = noise(args.rate, args.bits, LEAD_IN, seed=1)
    test = noise(args.rate, args.bits, args.seconds, seed=2)
    signal = np.concatenate([lead, test])

    tmp = tempfile.mkdtemp(prefix="bitcheck-")
    src = os.path.join(tmp, "src.f32")
    (signal / scale).astype("<f4").tofile(src)  # exact: |int| < 2^24

    if args.force_rate:
        subprocess.run(
            ["pw-metadata", "-n", "settings", "0", "clock.force-rate", str(args.rate)],
            check=True, stdout=subprocess.DEVNULL,
        )
    play = subprocess.Popen(
        ["aplay", "-q", "-D", "pipewire", "-t", "raw", "-f", "FLOAT_LE",
         "-r", str(args.rate), "-c", "2", src]
    )
    try:
        if args.move_to:
            node = stream_node(play.pid)
            if node is None:
                print("FAIL: stream node not found")
                return 2
            subprocess.run(
                ["pw-metadata", str(node), "target.object", args.move_to],
                check=True, stdout=subprocess.DEVNULL, timeout=5,
            )
        hw, switch = playback_params(args.rate)
        if hw is None:
            print("FAIL: loopback playback side never opened")
            return 2
        hw_rate = int(hw["rate"].split()[0])
        after = f", after {switch:.2f} s" if switch else ""
        print(f"loopback: {hw['format']} {hw_rate} Hz, period {hw['period_size']}{after}")
        if hw_rate != args.rate:
            print(f"FAIL: PipeWire runs the DAC at {hw_rate} Hz, not {args.rate} Hz (resampled)")
            return 1
        # snd-aloop needs the same format, rate, channels and access on both sides.
        left, right = os.path.join(tmp, "l.raw"), os.path.join(tmp, "r.raw")
        subprocess.run(
            ["arecord", "-q", "-I", "-D", "hw:Loopback,1,0", "-f", hw["format"],
             "-r", str(hw_rate), "-c", "2", "-d", str(int(LEAD_IN + args.seconds + 2)), left, right],
            check=True,
        )
    finally:
        play.wait()
        if args.force_rate:
            subprocess.run(
                ["pw-metadata", "-n", "settings", "0", "clock.force-rate", "0"],
                check=True, stdout=subprocess.DEVNULL,
            )

    if hw["format"] != "S32_LE":
        print(f"FAIL: unexpected loopback format {hw['format']}")
        return 2
    got = np.stack([np.fromfile(left, "<i4"), np.fromfile(right, "<i4")], axis=1)
    want = (test.reshape(-1, 2) << (32 - args.bits)).astype(np.int64)

    # Find the start of the test signal in the recording.
    key = want[:64, 0]
    starts = np.flatnonzero(got[:, 0] == key[0])
    start = next(
        (s for s in starts if np.array_equal(got[s:s + 64, 0], key)), None
    )
    if start is None:
        peak = np.abs(got).max() / 2**31 if got.size else 0
        print(f"FAIL: test signal not found unchanged (peak of recording {peak:.4f} FS)")
        return 1
    seg = got[start:start + len(want)].astype(np.int64)
    if len(seg) < len(want):
        print(f"FAIL: recording ends early ({len(seg)} of {len(want)} frames)")
        return 1
    diff = seg != want
    if diff.any():
        first = int(np.flatnonzero(diff.any(axis=1))[0])
        print(f"FAIL: {int(diff.sum())} samples differ, first at frame {first}")
        return 1
    print(f"OK: {len(want)} frames ({args.seconds:g} s, {args.bits} bit, {args.rate} Hz) bit-exact")
    return 0


if __name__ == "__main__":
    sys.exit(main())
