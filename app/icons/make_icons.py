"""Draw the app and tray icons: `python make_icons.py` (no packages needed).

Two arrows, one going out and one coming in, on a rounded Windows 11 tile.
Writes icon.ico, icon.png, tray.rgba and tray-hidden.rgba next to this file.
"""
import math
import pathlib
import struct
import sys
import zlib

BLUE = ((61, 196, 255), (11, 82, 214))   # top left, bottom right
GREY = ((170, 176, 184), (105, 112, 122))
SUPERSAMPLE = 4

# On a 256 x 256 canvas. The second arrow is the first turned half a turn.
OUT = [((68, 142), (146, 64)), ((104, 60), (150, 60)), ((150, 60), (150, 106))]
BACK = [(((256 - a[0]), (256 - a[1])), ((256 - b[0]), (256 - b[1]))) for a, b in OUT]


def distance(px, py, segment):
    (ax, ay), (bx, by) = segment
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(px - ax - t * dx, py - ay - t * dy)


def tile_contains(px, py, margin, radius):
    low, high = margin + radius, 256 - margin - radius
    dx = max(low - px, 0, px - high)
    dy = max(low - py, 0, py - high)
    return math.hypot(dx, dy) <= radius


def render(size, colours):
    """RGBA bytes. Small sizes get a fuller tile and heavier strokes."""
    small = size <= 48
    margin = 0 if small else 10
    radius = 60 if small else 56
    half = (32 if size <= 24 else 29 if small else 24) / 2
    zoom = 1.08 if small else 1.0
    top, bottom = colours

    out = bytearray()
    for y in range(size):
        for x in range(size):
            total = [0.0, 0.0, 0.0]
            covered = 0
            for sy in range(SUPERSAMPLE):
                for sx in range(SUPERSAMPLE):
                    px = (x + (sx + 0.5) / SUPERSAMPLE) * 256 / size
                    py = (y + (sy + 0.5) / SUPERSAMPLE) * 256 / size
                    if not tile_contains(px, py, margin, radius):
                        continue
                    t = max(0.0, min(1.0, (px + py - 2 * margin) / (2 * (256 - 2 * margin))))
                    colour = [a + (b - a) * t for a, b in zip(top, bottom)]
                    gx, gy = 128 + (px - 128) / zoom, 128 + (py - 128) / zoom
                    if min(distance(gx, gy, s) for s in OUT) <= half:
                        colour = [255.0, 255.0, 255.0]
                    elif min(distance(gx, gy, s) for s in BACK) <= half:
                        colour = [c + (255 - c) * 0.62 for c in colour]
                    total = [a + b for a, b in zip(total, colour)]
                    covered += 1
            if covered:
                out += bytes(round(c / covered) for c in total)
                out.append(round(covered * 255 / SUPERSAMPLE ** 2))
            else:
                out += b'\0\0\0\0'
    return bytes(out)


def png(width, height, rgba):
    rows = b''.join(b'\0' + rgba[y * width * 4:(y + 1) * width * 4] for y in range(height))

    def chunk(kind, data):
        return (struct.pack('>I', len(data)) + kind + data
                + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff))

    return (b'\x89PNG\r\n\x1a\n'
            + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(rows, 9))
            + chunk(b'IEND', b''))


def preview(path):
    """A sheet of the sizes Windows uses, on a dark and a light background."""
    shown = [(256, BLUE), (48, BLUE), (32, BLUE), (24, BLUE), (16, BLUE), (32, GREY)]
    width, height = 560, 560
    sheet = bytearray()
    for y in range(height):
        shade = 32 if y < height // 2 else 243
        sheet += bytes((shade, shade, shade, 255)) * width
    images = [(s, render(s, c)) for s, c in shown]
    for band in (0, height // 2):
        left = 12
        for size, image in images:
            top = band + (height // 2 - size) // 2
            for y in range(size):
                for x in range(size):
                    r, g, b, a = image[(y * size + x) * 4:(y * size + x) * 4 + 4]
                    at = ((top + y) * width + left + x) * 4
                    for i, c in enumerate((r, g, b)):
                        sheet[at + i] = (c * a + sheet[at + i] * (255 - a)) // 255
            left += size + 28
    pathlib.Path(path).write_bytes(png(width, height, bytes(sheet)))


def main():
    here = pathlib.Path(__file__).parent
    sizes = [16, 20, 24, 32, 40, 48, 64, 256]
    images = [png(s, s, render(s, BLUE)) for s in sizes]

    offset = 6 + 16 * len(sizes)
    entries = b''
    for size, data in zip(sizes, images):
        entries += struct.pack('<BBBBHHII', size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    (here / 'icon.ico').write_bytes(
        struct.pack('<HHH', 0, 1, len(sizes)) + entries + b''.join(images))
    (here / 'icon.png').write_bytes(images[-1])
    (here / 'tray.rgba').write_bytes(render(32, BLUE))
    (here / 'tray-hidden.rgba').write_bytes(render(32, GREY))


if __name__ == '__main__':
    if len(sys.argv) == 3 and sys.argv[1] == '--preview':
        preview(sys.argv[2])
    else:
        main()
