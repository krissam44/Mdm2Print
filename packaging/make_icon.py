"""Génère md2print.png (256 px) et md2print.ico à partir du dessin de gui.rs::app_icon."""
import struct, zlib, sys, os

def design(s=32):
    px = []
    for y in range(s):
        row = []
        for x in range(s):
            inside = 5 <= x < 27 and 2 <= y < 30 and not (x > 19 and y < 2 + (x - 19))
            if inside:
                band = 12 <= y < 22 and 9 <= x < 23 and y % 3 != 2
                row.append((255, 255, 255, 255) if band else (0, 103, 192, 255))
            else:
                row.append((0, 0, 0, 0))
        px.append(row)
    return px

def scaled(size):
    d = design()
    return [[d[y * 32 // size][x * 32 // size] for x in range(size)] for y in range(size)]

def png(size):
    px = scaled(size)
    raw = b"".join(b"\x00" + b"".join(bytes(c) for c in row) for row in px)
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))

out = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.abspath(__file__))
sizes = [16, 24, 32, 48, 64, 128, 256]
imgs = [png(s) for s in sizes]
ico = struct.pack("<HHH", 0, 1, len(sizes))
off = 6 + 16 * len(sizes)
for s, data in zip(sizes, imgs):
    ico += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), off)
    off += len(data)
ico += b"".join(imgs)
open(os.path.join(out, "md2print.ico"), "wb").write(ico)
open(os.path.join(out, "md2print.png"), "wb").write(imgs[-1])
