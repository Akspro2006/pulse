"""Draws the performance graphs in docs/ from measured numbers.

Run from the repository root:  python docs/charts.py
Writes docs/performance.svg and docs/open-time.svg, which follow the light or dark theme
(prefers-color-scheme), and docs/compare.svg, the README's panel in the colours of Pulse's own
window. Every bar carries its value, so colour is never the only cue.
"""

# one colour per app, the same in every graph
SERIES = {
    "NitroSense": ("#00b894", "#00a888"),
    "Pulse 1.6": ("#f47230", "#e76624"),
    "Pulse 1.12.4": ("#257de0", "#338ced"),
}
ORDER = ["NitroSense", "Pulse 1.6", "Pulse 1.12.4"]


def chart(title_note, panels, width=760):
    """panels: [(title, subtitle, max, [(row label, [(series, value, text)])])]"""
    LX, BX, BW, BH, GAP = 0, 210, 450, 16, 2
    out, y = [], 54
    for title, sub, mx, rows in panels:
        out.append(f'<text class="t1" x="{LX}" y="{y}">{title}</text>')
        out.append(f'<text class="t2" x="{LX}" y="{y + 18}">{sub}</text>')
        y += 36
        top = y
        for label, bars in rows:
            h = len(bars) * BH + (len(bars) - 1) * GAP
            out.append(f'<text class="t1s" x="{LX}" y="{y + h / 2 + 5:.0f}">{label}</text>')
            for name, v, txt in bars:
                w = max(3.0, BW * v / mx)
                r = min(4, w / 2)
                cls = "s" + str(ORDER.index(name))
                # square at the baseline, rounded at the data end
                out.append(
                    f'<path class="{cls}" d="M{BX} {y} h{w - r:.1f} a{r} {r} 0 0 1 {r} {r} v{BH - 2 * r} '
                    f'a{r} {r} 0 0 1 -{r} {r} h-{w - r:.1f} z"><title>{label}, {name}: {txt}</title></path>'
                )
                out.append(f'<text class="v" x="{BX + w + 8:.1f}" y="{y + BH - 3}">{txt}</text>')
                y += BH + GAP
            y += 14
        out.append(f'<line class="axis" x1="{BX}" x2="{BX}" y1="{top - 4}" y2="{y - 12}"/>')
        y += 24
    used = sorted({b[0] for _, _, _, rows in panels for _, bars in rows for b in bars}, key=ORDER.index)
    legend, lx = [], 0
    for name in used:
        legend.append(f'<rect class="s{ORDER.index(name)}" x="{lx}" y="0" width="12" height="12" rx="2"/>'
                      f'<text class="t2" x="{lx + 18}" y="11">{name}</text>')
        lx += 18 + len(name) * 7.4 + 22
    y += 4
    out.append(f'<text class="t2" x="{LX}" y="{y}">{title_note}</text>')
    H = y + 12
    W2, H2 = width + 48, H + 24
    light = " ".join(f".s{i}{{fill:{SERIES[n][0]}}}" for i, n in enumerate(ORDER))
    dark = " ".join(f".s{i}{{fill:{SERIES[n][1]}}}" for i, n in enumerate(ORDER))
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W2}" height="{H2}" viewBox="0 0 {W2} {H2}" font-family="Segoe UI, system-ui, sans-serif" role="img">
<style>
.t1{{font-size:15px;font-weight:600;fill:#191919}} .t1s{{font-size:13.5px;fill:#191919}} .t2{{font-size:12.5px;fill:#666666}} .v{{font-size:12.5px;fill:#191919}}
{light} .axis{{stroke:#c9c9c9;stroke-width:1}} .bg{{fill:#ffffff;stroke:#d8dee4}}
@media (prefers-color-scheme: dark) {{
.t1,.t1s,.v{{fill:#efefef}} .t2{{fill:#9c9c9c}} {dark} .axis{{stroke:#444444}} .bg{{fill:#0d1117;stroke:#30363d}}
}}
</style>
<rect class="bg" x="0.5" y="0.5" width="{W2 - 1}" height="{H2 - 1}" rx="10"/>
<g transform="translate(24,14)">
<g transform="translate(0,16)">{"".join(legend)}</g>
{chr(10).join(out)}
</g>
</svg>
'''


NS, OLD, NEW = ORDER

performance = chart(
    "Measured on a Nitro 5 AN515-58 (i5-12500H, 16 GB), Pulse with Screen glow running.",
    [
        ("Memory with the window open", "working set, MB", 190, [
            ("Window open", [(NS, 171, "171 MB"), (OLD, 76, "76 MB"), (NEW, 30, "30 MB")]),
        ]),
        ("Memory with the window closed", "private memory, MB: what stays in the background", 190, [
            ("In the background", [(NS, 13, "13 MB (service only)"), (OLD, 41, "41 MB"), (NEW, 29, "29 MB (18 for Screen glow)")]),
        ]),
        ("CPU with the window open", "% of the whole processor, 10-second average", 8, [
            ("Window open", [(NS, 6.96, "7.0 %"), (NEW, 1.21, "1.2 %")]),
        ]),
    ],
)

open_time = chart(
    "Time from asking for the app to its window on screen. NitroSense opened from the Start menu; "
    "Pulse by the same signal its key sends.",
    [
        ("Opening the app", "seconds until the window is on screen", 14, [
            ("First open", [(NS, 13.16, "13.2 s"), (NEW, 0.10, "0.10 s")]),
            ("Opened again", [(NS, 6.44, "6.4 s"), (NEW, 0.075, "0.08 s")]),
        ]),
    ],
)

def compare(panels, note, width=1160, height=330):
    """The README's panel: one small graph per measure, NitroSense above Pulse."""
    # panels: [(title, unit note, NitroSense, its text, Pulse, its text)]
    colw, out = (width - 72 + 44) / len(panels), []
    for i, (title, sub, a, atxt, b, btxt) in enumerate(panels):
        x, w = 36 + i * colw, colw - 44
        out.append(f'<text class="h" x="{x:.0f}" y="58">{title}</text><text class="n" x="{x:.0f}" y="84">{sub}</text>')
        for y, name, v, txt, cls in ((130, "NitroSense", a, atxt, "a"), (206, "Pulse", b, btxt, "b")):
            bw = max(4.0, w * v / a)
            r = min(5, bw / 2)
            out.append(f'<text class="n" x="{x:.0f}" y="{y}">{name}</text><text class="v {cls}v" x="{x + w:.0f}" y="{y}" text-anchor="end">{txt}</text>'
                       f'<rect class="track" x="{x:.0f}" y="{y + 12}" width="{w:.0f}" height="14" rx="5"/>'
                       f'<path class="{cls}" d="M{x:.0f} {y + 12} h{bw - r:.1f} a{r} {r} 0 0 1 {r} {r} v{14 - 2 * r} a{r} {r} 0 0 1 -{r} {r} h-{bw - r:.1f} z"/>')
    out.append(f'<text class="n" x="36" y="{height - 28}">{note}</text>')
    alt = "; ".join(f"{t}: NitroSense {x}, Pulse {y}" for t, _, _, x, _, y in panels)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="Bahnschrift, 'DIN Alternate', 'Segoe UI', system-ui, sans-serif" role="img" aria-label="{alt}">
<style>
.h{{font-size:23px;font-weight:600;fill:#e4ebf8}} .n{{font-size:16.5px;fill:#98a5c2}} .v{{font-size:22px;font-weight:600}} .av{{fill:#c3cde2}} .bv{{fill:#3fd0ff}}
.track{{fill:#18243c}} .a{{fill:#7483a6}} .b{{fill:#3fd0ff}}
</style>
<rect x="1" y="1" width="{width - 2}" height="{height - 2}" rx="16" fill="#0c1322" stroke="#2a3a5c" stroke-width="2"/>
{chr(10).join(out)}
</svg>
'''


side_by_side = compare(
    [
        ("Time to open", "until the window is on screen, second time on", 6.44, "6.4 s", 0.075, "0.08 s"),
        ("Memory, window open", "working set", 171, "171 MB", 30, "30 MB"),
        ("Processor, window open", "10-second average", 6.96, "7.0 %", 1.21, "1.2 %"),
    ],
    "NitroSense 3.1 and Pulse 1.12.4 on the same Nitro 5 AN515-58, Pulse with Screen glow running.",
)

if __name__ == "__main__":
    open("docs/performance.svg", "w", encoding="utf-8").write(performance)
    open("docs/open-time.svg", "w", encoding="utf-8").write(open_time)
    open("docs/compare.svg", "w", encoding="utf-8").write(side_by_side)
