"""Loopback-only protocol 47 fixture for rendering integration tests.

Not a game server. Serves a small static world, deliberately fragments packets,
enables zlib compression, and checks that keep-alive replies arrive.
"""
import argparse
import json
import pathlib
import socket
import struct
import time
import zlib
import base64


def varint(value):
    value &= 0xffffffff
    out = bytearray()
    while True:
        part = value & 127
        value >>= 7
        out.append(part | (128 if value else 0))
        if not value:
            return bytes(out)


def string(value):
    raw = value.encode("utf-8")
    return varint(len(raw)) + raw


def exact(stream, count):
    data = bytearray()
    while len(data) < count:
        part = stream.recv(count - len(data))
        if not part:
            raise EOFError()
        data.extend(part)
    return bytes(data)


def read_varint(stream):
    value = 0
    for i in range(5):
        b = exact(stream, 1)[0]
        value |= (b & 127) << (i * 7)
        if not b & 128:
            return value
    raise ValueError("bad varint")


def send(stream, packet, compressed=True):
    body = (varint(len(packet)) + zlib.compress(packet)) if compressed and len(packet) >= 64 else ((b"\0" if compressed else b"") + packet)
    stream.sendall(varint(len(body)) + body)


def receive(stream, compressed=True):
    import io
    data = exact(stream, read_varint(stream))
    if compressed:
        source = io.BytesIO(data)
        size = 0
        for i in range(5):
            b = source.read(1)[0]
            size |= (b & 127) << (i * 7)
            if not b & 128:
                break
        data = source.read()
        if size:
            data = zlib.decompress(data)
            assert len(data) == size
    return data


def chunk(cx, cz):
    states = bytearray(8192)
    # One section at y=48..63, with top at 63.
    for y in range(16):
        for z in range(16):
            for x in range(16):
                block = 2 if y == 15 else 3 if y > 11 else 1
                if y == 15 and (x + cx * 16) % 12 == 0:
                    block = 5
                struct.pack_into("<H", states, 2 * ((y * 16 + z) * 16 + x), block << 4)
    data = bytes(states) + b"\xff" * 2048 + b"\xff" * 2048 + b"\x01" * 256
    return b"\x21" + struct.pack(">iiBH", cx, cz, 1, 8) + varint(len(data)) + data


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--ready", type=pathlib.Path, required=True)
    parser.add_argument("--report", type=pathlib.Path, required=True)
    args = parser.parse_args()
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(60)
        args.ready.write_text(str(listener.getsockname()[1]))
        stream, _ = listener.accept()
        with stream:
            stream.settimeout(20)
            handshake = receive(stream, False)
            assert handshake[0:2] == b"\0\x2f" and handshake[-1] == 2
            login = receive(stream, False)
            assert login[0] == 0
            send(stream, b"\x03\x40", False)
            send(stream, b"\x02" + string("00000000-0000-0000-0000-000000000001") + string("RustPlayer"))
            send(stream, b"\x01" + struct.pack(">iBBBB", 1, 0, 0, 2, 20) + string("default") + b"\0")
            for x in range(-2, 3):
                for z in range(-2, 3):
                    send(stream, chunk(x, z))
            send(stream, b"\x08" + struct.pack(">dddffB", .5, 64., .5, 140., 12., 0))
            send(stream, b"\x06" + struct.pack(">f", 20.) + varint(20) + struct.pack(">f", 5.))
            send(stream, b"\x39\x00" + struct.pack(">ff", .05, .1))
            # Real player-window slots exercise block and item inventory icons.
            inventory = bytearray(b"\x30\x00" + struct.pack(">h", 45))
            for index in range(45):
                if index == 36:
                    inventory.extend(struct.pack(">hBhB", 1, 64, 0, 0))
                elif index == 37:
                    inventory.extend(struct.pack(">hBhB", 267, 1, 0, 0))
                else:
                    inventory.extend(struct.pack(">h", -1))
            send(stream, bytes(inventory))
            # Profile properties exercise cached/default skins without credentials.
            uuid = bytes.fromhex("00000000000000000000000000000002")
            skins = sorted(pathlib.Path("assets/skins").glob("*.png"))
            skins = [p for p in skins if len(p.stem) == 64 and all(c in "0123456789abcdef" for c in p.stem)]
            profile = bytearray(b"\x38\x00\x01" + uuid + string("LoopbackPlayer"))
            profile.extend(varint(1 if skins else 0))
            if skins:
                value = base64.b64encode(json.dumps({"textures":{"SKIN":{"url":"https://textures.minecraft.net/texture/" + skins[0].stem}}}).encode()).decode()
                profile.extend(string("textures") + string(value) + b"\x00")
            profile.extend(b"\x00\x05\x00")
            send(stream, bytes(profile))
            send(stream, b"\x0c" + varint(42) + uuid + struct.pack(">iiiBBh", -96, 2048, -96, 224, 0, 267) + b"\x00\x00\x7f")
            send(stream, b"\x0f" + varint(43) + bytes([90]) + struct.pack(">iiiBBBhhh", -192, 2048, -224, 224, 0, 224, 0, 0, 0) + b"\x00\x00\x7f")
            send(stream, b"\x0e" + varint(44) + bytes([78]) + struct.pack(">iiiBBi", -224, 2048, -128, 0, 224, 0))
            send(stream, b"\x1c" + varint(44) + b"\x0a\x04\x7f")
            send(stream, b"\x11" + varint(45) + struct.pack(">iiih", -128, 2080, -160, 7))
            send(stream, b"\x0e" + varint(46) + bytes([2]) + struct.pack(">iiiBBihhh", -160, 2048, -128, 0, 0, 1, 0, 0, 0))
            send(stream, b"\x1c" + varint(46) + bytes([0xaa]) + struct.pack(">hBhB", 264, 1, 0, 0) + b"\x7f")
            # Painting uses a block anchor, unlike the fixed-point object positions.
            anchor = ((-4 & 0x3ffffff) << 38) | (65 << 26) | (-9 & 0x3ffffff)
            send(stream, b"\x10" + varint(47) + string("Match") + struct.pack(">QB", anchor, 0))
            for entity_id, kind, x, y, z in [
                (48, 1, -8, 64, -5), (49, 10, -10, 64, -7),
                (50, 51, -9, 65, -10), (51, 66, -4, 66, -4),
                (52, 90, -2, 65, -3), (53, 2, -5, 64, -4),
            ]:
                send(stream, b"\x0e" + varint(entity_id) + bytes([kind]) + struct.pack(">iiiBBi", x * 32, y * 32, z * 32, 0, 224, 0))
            send(stream, b"\x1c" + varint(53) + bytes([0xaa]) + struct.pack(">hBhB", 5, 1, 0, 0) + b"\x7f")
            send(stream, b"\x02" + string('{"text":"Protocol 47 loopback world loaded"}') + b"\0")
            send(stream, b"\x00" + varint(123456))
            report = {"settings": False, "brand": False, "keepalive": False, "movement_packets": 0, "entities_spawned": 12, "skin_property": bool(skins)}
            try:
                while True:
                    packet = receive(stream)
                    if packet[0] == 0x15:
                        report["settings"] = True
                    if packet[0] == 0x17:
                        report["brand"] = b"MC|Brand" in packet
                    if packet == b"\0" + varint(123456):
                        report["keepalive"] = True
                    if packet[0] in (3, 4, 5, 6):
                        report["movement_packets"] += 1
            except (EOFError, ConnectionError, socket.timeout):
                pass
            args.report.write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
