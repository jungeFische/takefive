#!/usr/bin/env python3
"""Screenshot of the web UI after a delay, through Chrome's DevTools protocol.

    tools/ui/shot.py URL OUT.png WIDTH HEIGHT

Starts headless Chrome with a throwaway profile and background networking
off, opens URL at WIDTH x HEIGHT (below 600 px wide as a phone), waits 4 s
so that the state from SSE and the cover are there, and saves a PNG. A plain
`chrome --screenshot` shoots at the load event, before the cover is asked
for, and renders at least 500 px wide.
"""
import base64, json, os, socket, struct, sys, time, urllib.request
import shutil, subprocess, tempfile

CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
if len(sys.argv) != 5:
    sys.exit(__doc__)
url, out, w, h = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
port = 9333
profile = tempfile.mkdtemp(prefix="tf-shot-")
chrome = subprocess.Popen(
    [CHROME, "--headless=new", f"--remote-debugging-port={port}", f"--user-data-dir={profile}",
     "--no-first-run", "--disable-background-networking", "--disable-component-update",
     "--disable-sync", "--disable-default-apps", "--disable-extensions",
     "--no-default-browser-check", "--hide-scrollbars", "about:blank"],
    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(50):
        try:
            tab = json.loads(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{port}/json/new?about:blank", method="PUT")).read()); break
        except Exception: time.sleep(0.2)
    ws = tab["webSocketDebuggerUrl"]; path = ws.split(str(port), 1)[1]
    s = socket.create_connection(("127.0.0.1", port))
    key = base64.b64encode(os.urandom(16)).decode()
    s.sendall(f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
    buf = b""
    while b"\r\n\r\n" not in buf: buf += s.recv(4096)
    buf = buf.split(b"\r\n\r\n", 1)[1]
    def send(msg):
        data = json.dumps(msg).encode(); mask = os.urandom(4)
        hdr = bytes([0x81]) + (bytes([0x80 | len(data)]) if len(data) < 126 else bytes([0x80 | 126]) + struct.pack(">H", len(data)))
        s.sendall(hdr + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))
    def recv(want):
        global buf
        while True:
            while len(buf) < 2: buf += s.recv(65536)
            n = buf[1] & 127; i = 2
            if n == 126:
                while len(buf) < 4: buf += s.recv(65536)
                n = struct.unpack(">H", buf[2:4])[0]; i = 4
            elif n == 127:
                while len(buf) < 10: buf += s.recv(65536)
                n = struct.unpack(">Q", buf[2:10])[0]; i = 10
            while len(buf) < i + n: buf += s.recv(1 << 20)
            msg = json.loads(buf[i:i + n]); buf = buf[i + n:]
            if msg.get("id") == want: return msg
    send({"id": 1, "method": "Emulation.setDeviceMetricsOverride", "params": {"width": w, "height": h, "deviceScaleFactor": 1, "mobile": w < 600}}); recv(1)
    send({"id": 2, "method": "Page.navigate", "params": {"url": url}}); recv(2)
    time.sleep(4)
    send({"id": 3, "method": "Page.captureScreenshot", "params": {"format": "png"}})
    open(out, "wb").write(base64.b64decode(recv(3)["result"]["data"]))
finally:
    chrome.terminate()
    chrome.wait()
    shutil.rmtree(profile, ignore_errors=True)
