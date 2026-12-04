#!/usr/bin/env python3
"""Answer mDNS queries for NAME with A V4 and AAAA V6 (cache-flush), as a
second responder such as pibuz's mdns-sd does for the host label it
registers (T3.3.5).

    responder.py NAME V4 V6 SECONDS

Run on another machine of the LAN, then make the target re-probe its name,
for example with `ip -6 addr add` of a spare address. With avahi on IPv4 and
IPv6 the target renames itself to NAME-2 within seconds; with takefive's
avahi-daemon.conf (IPv4 only) it keeps its name.
"""
import ipaddress, socket, struct, sys, time

name, v4, v6, secs = sys.argv[1], sys.argv[2], sys.argv[3], float(sys.argv[4])
label = name.rstrip(".").split(".")[0].lower().encode()
qname = b"".join(bytes([len(l)]) + l.encode() for l in name.rstrip(".").split(".")) + b"\0"

def answer():
    pkt = struct.pack("!HHHHHH", 0, 0x8400, 0, 2, 0, 0)
    pkt += qname + struct.pack("!HHIH", 1, 0x8001, 120, 4) + socket.inet_aton(v4)
    a6 = ipaddress.IPv6Address(v6).packed
    pkt += qname + struct.pack("!HHIH", 28, 0x8001, 120, 16) + a6
    return pkt

s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
s.bind(("", 5353))
s.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP,
             socket.inet_aton("224.0.0.251") + socket.inet_aton("0.0.0.0"))
s.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 255)
s.settimeout(0.5)
end, sent = time.time() + secs, 0
while time.time() < end:
    try:
        data, src = s.recvfrom(9000)
    except socket.timeout:
        continue
    flags = struct.unpack("!H", data[2:4])[0]
    if flags & 0x8000 == 0 and label in data.lower():   # a query naming the host
        s.sendto(answer(), ("224.0.0.251", 5353))
        sent += 1
print(f"answered {sent} queries for {name}")
