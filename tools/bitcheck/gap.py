#!/usr/bin/env python3
"""Does the start of a track get lost when the rate changes? (T2.3.3)

    gap.py make DIR      writes A.wav (44.1 kHz tone, 2 s) and B.wav (96 kHz
                         noise, 3 s)
    gap.py check DIR     compares DIR/rec.wav (recorded from the DAC's monitor
                         at 96 kHz, s32) with B.wav: frames missing at B's
                         start, whether the rest is bit-exact, silence before

The procedure, as "takefive" in the test VM (docs/tests/titelwechsel.md):
a copy of pw-cat named "pibuz" plays A, then B, so the core treats them as
pibuz's streams; pw-record records the DAC's monitor meanwhile.
"""
import sys, wave
import numpy as np

def write(path, rate, data):
    pcm = (np.clip(data, -1, 1 - 2**-23) * 2**23).astype(np.int32)
    raw = b"".join(int(v).to_bytes(3, "little", signed=True) for v in pcm.reshape(-1))
    with wave.open(path, "wb") as w:
        w.setnchannels(2); w.setsampwidth(3); w.setframerate(rate); w.writeframes(raw)

def b_signal():
    rng = np.random.default_rng(2333)
    return (rng.integers(-2**21, 2**21, size=(96000 * 3, 2)) / 2**23).astype(np.float64)

cmd, d = sys.argv[1], sys.argv[2]
if cmd == "make":
    t = np.arange(44100 * 2) / 44100
    a = 0.3 * np.sin(2 * np.pi * 440 * t)
    write(f"{d}/A.wav", 44100, np.stack([a, a], axis=1))
    write(f"{d}/B.wav", 96000, b_signal())
else:
    b = b_signal()
    with wave.open(f"{d}/rec.wav") as w:
        assert w.getframerate() == 96000 and w.getsampwidth() == 4, (w.getframerate(), w.getsampwidth())
        rec = np.frombuffer(w.readframes(w.getnframes()), dtype="<i4").reshape(-1, 2) / 2**31
    # Find B by a chunk from its middle, which surely arrived.
    probe = b[96000:96000 + 64, 0]
    same = lambda x, y: np.allclose(x, y, rtol=0, atol=2**-22)
    hits = np.where(np.abs(rec[:, 0] - probe[0]) <= 2**-22)[0]
    off = next(h - 96000 for h in hits if same(rec[h:h + 64, 0], probe))
    # First sample of B that arrived, and whether all after it are exact.
    first = next(i for i in range(len(b)) if off + i >= 0 and same(rec[off + i:off + i + 32], b[i:i + 32]))
    tail = min(len(b), len(rec) - off)
    exact = np.array_equal(rec[off + first:off + tail], b[first:tail])
    close = same(rec[off + first:off + tail], b[first:tail])
    # Silence before B: zero frames right before where B's audio begins.
    start = off + first
    k = start
    while k > 0 and not rec[k - 1].any():
        k -= 1
    print(f"B starts at recording frame {start}; missing at B's start: {first} frames "
          f"({first / 96:.1f} ms); rest bit-exact: {exact} (within 1 LSB24: {close}); silence before it: "
          f"{(start - k) / 96:.1f} ms")
