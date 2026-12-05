#!/usr/bin/env python3
"""Draw the results chart as two static SVGs (light and dark).

    python3 scripts/make_chart.py

Values are the medians in the README table (25 ms per request, 3 runs).
The x axis is logarithmic because the two sides differ by up to four
orders of magnitude.
"""
import math
from pathlib import Path

ROWS = [
    # (label, detail, live_ms, local_ms, speedup text)
    ("One student and its cohort", "2 API requests vs 1 SQL join", 51.5, 0.004, "over 10,000× faster"),
    ("Average grade per cohort", "every resource vs 1 SQL query", 6990.0, 16.1, "about 430× faster"),
]

THEMES = {
    "light": dict(surface="#ffffff", text="#191919", muted="#666666", grid="#e7e7e7",
                  axis="#c2c2c2", local="#257de0", live="#f47230", link="#c2c2c2"),
    "dark": dict(surface="#191919", text="#efefef", muted="#9c9c9c", grid="#303030",
                 axis="#474747", local="#338ced", live="#e76624", link="#474747"),
}

W, H = 860, 400
LEFT, RIGHT = 250, 40
TOP, BOTTOM = 132, 62
LO, HI = -3, 4  # 0.001 ms .. 10,000 ms
TICKS = [(-3, "0.001 ms"), (-2, "0.01 ms"), (-1, "0.1 ms"), (0, "1 ms"),
         (1, "10 ms"), (2, "100 ms"), (3, "1 s"), (4, "10 s")]
FONT = 'system-ui, -apple-system, "Segoe UI", Helvetica, Arial, sans-serif'


def x(ms):
    return LEFT + (math.log10(ms) - LO) / (HI - LO) * (W - LEFT - RIGHT)


def fmt(ms):
    if ms >= 1000:
        return f"{ms / 1000:.2f} s"
    if ms >= 10:
        return f"{ms:.1f} ms"
    return f"{ms:g} ms"


def draw(t):
    plot_h = H - TOP - BOTTOM
    step = plot_h / len(ROWS)
    o = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}" '
        f'role="img" aria-labelledby="t d" font-family=\'{FONT}\'>',
        '<title id="t">Same question, over the API and from the local copy</title>',
        '<desc id="d">At 25 ms per request, one student and its cohort takes 51.5 ms over the API '
        'and 0.004 ms from the local SQL copy. Average grade per cohort takes 6.99 s over the API '
        'and 16.1 ms from the local copy.</desc>',
        f'<rect width="{W}" height="{H}" rx="12" fill="{t["surface"]}"/>',
        f'<text x="28" y="40" font-size="19" font-weight="600" fill="{t["text"]}">'
        'Same question, over the API and from the local copy</text>',
        f'<text x="28" y="63" font-size="13" fill="{t["muted"]}">'
        'Test API with 4,021 linked resources at 25 ms per request. Median of 3 runs. Log scale.</text>',
        # legend
        f'<circle cx="34" cy="92" r="6" fill="{t["local"]}"/>',
        f'<text x="46" y="96.5" font-size="13" fill="{t["text"]}">Local copy (SQL)</text>',
        f'<circle cx="184" cy="92" r="6" fill="{t["live"]}"/>',
        f'<text x="196" y="96.5" font-size="13" fill="{t["text"]}">Live API</text>',
    ]
    # grid and ticks
    for exp, label in TICKS:
        gx = LEFT + (exp - LO) / (HI - LO) * (W - LEFT - RIGHT)
        o.append(f'<line x1="{gx:.1f}" y1="{TOP}" x2="{gx:.1f}" y2="{H - BOTTOM}" stroke="{t["grid"]}" stroke-width="1"/>')
        o.append(f'<text x="{gx:.1f}" y="{H - BOTTOM + 20}" font-size="12" text-anchor="middle" fill="{t["muted"]}">{label}</text>')
    o.append(f'<line x1="{LEFT}" y1="{H - BOTTOM}" x2="{W - RIGHT}" y2="{H - BOTTOM}" stroke="{t["axis"]}" stroke-width="1"/>')
    o.append(f'<text x="{(LEFT + W - RIGHT) / 2:.1f}" y="{H - 14}" font-size="12" text-anchor="middle" fill="{t["muted"]}">'
             'Time to answer (shorter is better)</text>')
    # rows
    for i, (label, detail, live, local, speed) in enumerate(ROWS):
        cy = TOP + step * i + step / 2 + 6
        x1, x2 = x(local), x(live)
        o.append(f'<text x="28" y="{cy - 2:.1f}" font-size="14" font-weight="600" fill="{t["text"]}">{label}</text>')
        o.append(f'<text x="28" y="{cy + 16:.1f}" font-size="12" fill="{t["muted"]}">{detail}</text>')
        o.append(f'<line x1="{x1:.1f}" y1="{cy:.1f}" x2="{x2:.1f}" y2="{cy:.1f}" stroke="{t["link"]}" stroke-width="2" stroke-linecap="round"/>')
        o.append(f'<text x="{(x1 + x2) / 2:.1f}" y="{cy - 14:.1f}" font-size="13" font-weight="600" text-anchor="middle" fill="{t["text"]}">{speed}</text>')
        for cx, color in ((x1, t["local"]), (x2, t["live"])):
            o.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="8" fill="{color}" stroke="{t["surface"]}" stroke-width="2"/>')
        o.append(f'<text x="{x1:.1f}" y="{cy + 27:.1f}" font-size="13" text-anchor="middle" fill="{t["text"]}">{fmt(local)}</text>')
        o.append(f'<text x="{x2:.1f}" y="{cy + 27:.1f}" font-size="13" text-anchor="middle" fill="{t["text"]}">{fmt(live)}</text>')
    o.append("</svg>")
    return "\n".join(o) + "\n"


if __name__ == "__main__":
    out = Path(__file__).resolve().parent.parent / "results"
    for name, theme in THEMES.items():
        path = out / f"chart-{name}.svg"
        path.write_text(draw(theme))
        print("wrote", path.relative_to(out.parent))
