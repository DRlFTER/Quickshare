"""Draws the README's two graphics into docs/, in light and dark.

Run from anywhere: python scripts/make_charts.py
No packages needed. The numbers below are measurements; change them only after
measuring again (see the notes under each graphic in README.md).
"""

from pathlib import Path
from xml.sax.saxutils import escape

DOCS = Path(__file__).resolve().parent.parent / "docs"

# Private memory and size on disk in MB, no transfer running:
# (headline, this app, this app as written, Google's app)
AGAINST_GOOGLE = [
    (("less memory", "in the background"), 6, "3–6 MB", 86),
    (("less memory", "while open"), 7.5, "7.5 MB", 88),
    (("smaller", "on disk"), 18, "18 MB", 139),
]

# MB/s, Galaxy S24 and a laptop with a Realtek RTL8852BE:
# (route, detail, speed)
SPEEDS = [
    ("Phone → PC", "Direct link, PC’s Wi-Fi disconnected", 45),
    ("PC → phone", "Over the PC’s own network", 9),
    ("Phone → PC", "Direct link, PC also on 2.4 GHz Wi-Fi", 8),
]

THEMES = {
    "light": {"panel": "#f6f8fa", "edge": "#d1d9e0", "text": "#1f2328",
              "muted": "#59636e", "idle": "#ced5dd", "track": "#e6eaef",
              "from": "#0a8fe0", "to": "#0b52d6"},
    "dark": {"panel": "#151b23", "edge": "#30363d", "text": "#f0f6fc",
             "muted": "#9198a1", "idle": "#363e49", "track": "#232a33",
             "from": "#3dc4ff", "to": "#4184ff"},
}
FONT = "'Segoe UI Variable Display', 'Segoe UI', system-ui, -apple-system, sans-serif"
WIDTH = 840


def text(x, y, content, fill, size=14, weight=400, anchor="start", extra=""):
    return (f'<text x="{x}" y="{y}" fill="{fill}" font-size="{size}" '
            f'font-weight="{weight}" text-anchor="{anchor}"{extra}>{content}</text>')


def rect(x, y, width, height, radius, fill, extra=""):
    return (f'<rect x="{x}" y="{y}" width="{width}" height="{height}" '
            f'rx="{radius}" fill="{fill}"{extra}/>')


def svg(c, height, title, body):
    """A rounded panel with the app's blue available as url(#blue)."""
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" '
        f'viewBox="0 0 {WIDTH} {height}" role="img" font-family="{FONT}">\n'
        f'<title>{escape(title)}</title>\n'
        f'<defs><linearGradient id="blue" x1="0" y1="0" x2="1" y2="1">'
        f'<stop stop-color="{c["from"]}"/><stop offset="1" stop-color="{c["to"]}"/>'
        f'</linearGradient></defs>\n'
        + rect(0.5, 0.5, WIDTH - 1, height - 1, 16, c["panel"], f' stroke="{c["edge"]}"')
        + "\n" + "\n".join(body) + "\n</svg>\n")


def icon(x, y, size):
    """The app's tile, on the same 256 grid as app/icons/make_icons.py."""
    return (
        f'<g transform="translate({x} {y}) scale({size / 236:.4f}) translate(-10 -10)">'
        '<linearGradient id="tile" x1="0" y1="0" x2="1" y2="1">'
        '<stop stop-color="#3dc4ff"/><stop offset="1" stop-color="#0b52d6"/></linearGradient>'
        '<rect x="10" y="10" width="236" height="236" rx="56" fill="url(#tile)"/>'
        '<g fill="none" stroke="#fff" stroke-width="26" stroke-linecap="round">'
        '<path d="M188 114 110 192M152 196H106V150" opacity=".62"/>'
        '<path d="M68 142 146 64M104 60H150V106"/></g></g>')


def against_google(c):
    """One square per megabyte: the whole block is Google's, the blue is ours."""
    column, per_row, side, pitch, floor = WIDTH / 3, 16, 10, 13, 304
    body = [icon(32, 24, 28),
            text(70, 44, "Quick Share for Windows", c["text"], 16, 600),
            rect(470, 33, 11, 11, 3, "url(#blue)"),
            text(488, 43, "This app", c["muted"], 13),
            rect(566, 33, 11, 11, 3, c["idle"]),
            text(584, 43, "Google’s Quick Share", c["muted"], 13),
            text(808, 43, "■ = 1 MB", c["muted"], 13, anchor="end"),
            rect(32, 68, WIDTH - 64, 1, 0, c["edge"])]
    for i, (words, ours, written, theirs) in enumerate(AGAINST_GOOGLE):
        left = i * column + 38
        if i:
            body.append(rect(round(i * column), 92, 1, 244, 0, c["edge"]))
        times = f"{round(theirs / ours)}×"
        body.append(text(left, 137, times, "url(#blue)", 54, 700,
                         extra=' letter-spacing="-1.5"'))
        beside = left + (100 if len(times) > 2 else 72)
        body.append(text(beside, 113, words[0], c["text"], 15, 600))
        body.append(text(beside, 133, words[1], c["muted"], 14))
        mine = round(ours)
        for n in range(theirs):
            row, col = divmod(n, per_row)
            body.append(rect(left + col * pitch, floor - row * pitch - side, side, side, 3,
                             "url(#blue)" if n < mine else c["idle"]))
        body.append(text(left, 336, written, "url(#blue)", 18, 700))
        body.append(text(left + per_row * pitch - 3, 336, f"{theirs} MB", c["muted"],
                         18, 600, anchor="end"))
    return svg(c, 362, "This app compared with Google's Quick Share", body)


def speeds(c):
    left, room, row = 320, 330, 76
    fastest = max(v for _, _, v in SPEEDS)
    body = []
    for i, (route, detail, speed) in enumerate(SPEEDS):
        top = 18 + i * row
        if i:
            body.append(rect(32, top - 1, WIDTH - 64, 1, 0, c["edge"]))
        seconds = 1000 / speed
        gigabyte = f"{seconds:.0f} s" if seconds < 90 else f"{seconds / 60:.0f} min"
        body += [
            text(32, top + 33, route, c["text"], 17, 600),
            text(32, top + 54, detail, c["muted"], 13),
            rect(left, top + 31, room, 14, 7, c["track"]),
            rect(left, top + 31, round(room * speed / fastest, 1), 14, 7, "url(#blue)"),
            text(808, top + 36,
                 f'{speed}<tspan font-size="14" font-weight="600" dx="5">MB/s</tspan>',
                 c["text"], 30, 700, anchor="end"),
            text(808, top + 57, f"1 GB in about {gigabyte}", c["muted"], 13, anchor="end"),
        ]
    return svg(c, 36 + len(SPEEDS) * row, "Transfer speed by situation", body)


def main():
    for theme, colours in THEMES.items():
        for name, draw in (("chart-vs-google", against_google), ("chart-speed", speeds)):
            path = DOCS / f"{name}-{theme}.svg"
            path.write_text(draw(colours), encoding="utf-8", newline="\n")
            print(path.name)


if __name__ == "__main__":
    main()
