#!/usr/bin/env python3
"""Play the core's routing role by hand (risk test R5).

Every stream starts in the silent sink "takefive-park". This moves the stream
of one program to the DAC, parks all others, and sets clock.force-rate to the
rate of the routed stream, the way the takefive core will.

    route.py pibuz|soloist|shairport-sync|<binary>   route that program
    route.py --none                                  park everything
    route.py --show                                  list streams

Run as the user that owns PipeWire.
"""

import json
import os
import subprocess
import sys

PARK = "takefive-park"


def dump():
    out = subprocess.run(["pw-dump"], capture_output=True, text=True, timeout=10).stdout
    return json.loads(out)


def streams(objs):
    """(node id, program, rate, target) for every output stream."""
    binary = {
        o["id"]: o["info"]["props"].get("application.process.binary")
        for o in objs if o.get("type") == "PipeWire:Interface:Client"
    }
    for o in objs:
        props = o.get("info", {}).get("props", {})
        if props.get("media.class") != "Stream/Output/Audio":
            continue
        fmt = (o["info"].get("params", {}).get("Format") or [{}])[0]
        yield (o["id"], binary.get(props.get("client.id")), fmt.get("rate"),
               props.get("node.name"), o["info"].get("state"))


def dac_sink(objs):
    """The DAC: $TF_DAC if set, else a USB sink, else the first ALSA sink."""
    if os.environ.get("TF_DAC"):
        return os.environ["TF_DAC"]
    names = [
        o["info"]["props"]["node.name"] for o in objs
        if o.get("info", {}).get("props", {}).get("media.class") == "Audio/Sink"
        and o["info"]["props"].get("node.name", "").startswith("alsa_output.")
    ]
    usb = [n for n in names if ".usb-" in n]
    return (usb or names or [None])[0]


def meta(*args):
    subprocess.run(["pw-metadata", *args], check=True, stdout=subprocess.DEVNULL, timeout=5)


def main():
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    objs = dump()
    found = list(streams(objs))
    if sys.argv[1] == "--show":
        for node, prog, rate, name, state in found:
            print(f"{node:>4} {prog} {rate} {state} {name}")
        return 0
    dac = dac_sink(objs)
    want = None if sys.argv[1] == "--none" else sys.argv[1]
    # A program may own several stream nodes (shairport-sync has one without a
    # format); route the one that has a format, preferring a running one.
    mine = [f for f in found if f[1] == want and f[2]]
    mine.sort(key=lambda f: f[4] != "running")
    routed = (mine[0][0], mine[0][2]) if mine else None
    # Park the others first, so the DAC never carries two streams.
    for node, *_ in found:
        if routed is None or node != routed[0]:
            meta(str(node), "target.object", PARK)
    if want and routed is None:
        print(f"no stream of {want}")
        return 1
    if routed:
        node, rate = routed
        if rate:
            meta("-n", "settings", "0", "clock.force-rate", str(rate))
        meta(str(node), "target.object", dac)
        print(f"{want}: node {node} -> {dac} at {rate} Hz")
    else:
        meta("-n", "settings", "0", "clock.force-rate", "0")
        print("all streams parked")
    return 0


if __name__ == "__main__":
    sys.exit(main())
