#!/usr/bin/env python3
"""T38: measure WCAG contrast for every text/background pair in ui.css.

Parses the :root (light) and [data-theme=dark] palettes and reports the
ratio for each foreground/background combination used by the UI. Body text
must reach 7:1 (ui.md §13); large text and non-text UI need 4.5:1 / 3:1.
"""
import re, sys

CSS = open("crates/rainbow-ui/src/ui.css").read()

def palette(block):
    out = {}
    for name, v in re.findall(r"(--[\w-]+):(#[0-9a-fA-F]{6}|#[0-9a-fA-F]{3})", block):
        if len(v) == 4:  # expand #fff -> #ffffff
            v = "#" + "".join(c * 2 for c in v[1:])
        out[name] = v
    return out

light = palette(re.search(r":root\{(.*?)\}", CSS, re.S).group(1))
dark = palette(re.search(r"\[data-theme=dark\]\{(.*?)\}", CSS, re.S).group(1))
# Index direction (B · Wire): cool paper light, cool dark.
index_light = palette(re.search(r"\[data-layout=index\]\{(.*?)\}", CSS, re.S).group(1))
index_dark = palette(re.search(r"\[data-layout=index\]\[data-theme=dark\]\{(.*?)\}", CSS, re.S).group(1))

def lum(hexc):
    def f(v):
        v /= 255
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = (int(hexc[i:i+2], 16) for i in (1, 3, 5))
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)

def ratio(a, b):
    la, lb = lum(a), lum(b)
    return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)

# (pair label, foreground var, background var, minimum, kind)
PAIRS = [
    ("body text", "--fg", "--bg", 7.0, "text"),
    ("body text on card", "--fg", "--card", 7.0, "text"),
    ("muted text", "--mut", "--bg", 7.0, "text"),
    ("muted text on card", "--mut", "--card", 7.0, "text"),
    ("button text", "--accent-text", "--accent", 4.5, "text"),
    ("accent text", "--accent", "--bg", 4.5, "text"),
    ("accent text on card", "--accent", "--card", 4.5, "text"),
    ("focus ring", "--focus", "--bg", 3.0, "non-text"),
    ("focus ring on card", "--focus", "--card", 3.0, "non-text"),
    ("border line (decoration only)", "--line", "--bg", 1.0, "decoration"),
]

bad = 0
for name, pal in [
    ("light", light),
    ("dark", dark),
    ("index-light", index_light),
    ("index-dark", index_dark),
]:
    print(f"== {name} ==")
    for label, fg, bg, minimum, kind in PAIRS:
        r = ratio(pal[fg], pal[bg])
        ok = r >= minimum
        bad += not ok
        print(f"  {label:32} {pal[fg]} on {pal[bg]}: {r:5.2f}:1 "
              f"(need >= {minimum:.1f}, {kind}) {'OK' if ok else 'FAIL'}")
sys.exit(1 if bad else 0)
