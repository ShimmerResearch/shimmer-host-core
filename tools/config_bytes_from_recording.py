"""The 384 configuration bytes (InfoMem) a recorded session read, as hex on one line.

    python tools/config_bytes_from_recording.py tests/data/<recording>.bytes.log

The handshake reads them with GET_INFOMEM (0x8E) in three 128-byte chunks; each reply is
[ACK][0x8D][128][128 bytes][checksum], possibly split across notifications.
"""

import re
import sys

LINE = re.compile(r"^\S+\s+(TX|RX)\s+\S+\s+\[([0-9A-Fa-fx ]*)\]")


def config_bytes(path: str) -> bytes:
    chunks, reading, rx = [], False, bytearray()
    for line in open(path, encoding="utf-8"):
        m = LINE.match(line)
        if not m:
            continue
        data = bytes(int(b, 16) for b in m.group(2).split())
        if m.group(1) == "TX":
            if reading:
                chunks.append(bytes(rx))
            reading, rx = data[:2] == b"\x8e\x80", bytearray()
        elif reading:
            rx.extend(data)
    if reading:
        chunks.append(bytes(rx))
    out = bytearray()
    for reply in chunks[:3]:
        assert reply[:3] == b"\xff\x8d\x80", reply[:3].hex()
        out.extend(reply[3:3 + 128])
    assert len(out) == 384, len(out)
    return bytes(out)


if __name__ == "__main__":
    print(config_bytes(sys.argv[1]).hex())
