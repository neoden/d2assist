#!/usr/bin/env python3
"""Cuts a tiny font for the language picker out of the site's CJK fonts.

The picker names each language in itself (日本語, 한국어, 简体中文, 繁體中文), which pages in other
languages could not draw without the full CJK fonts. This writes <site>/fonts/labels.css:
@font-face rules for the family "D2A Language Names", one per needed slice, each holding only
the label characters, at regular weight, inlined as data: URIs (a few KB in all).

Needs fontTools and brotli (web/fetch-fonts.sh sets them up in target/fonttools).
Usage: label-font.py <site dir>
"""
import base64
import io
import pathlib
import re
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

# Font dir -> the characters of the labels drawn with it. Each language's own font draws its name,
# so the glyphs have the right regional shapes. The character sets must not overlap.
LABELS = {"ja": "日本語", "ko": "한국어", "zh-CN": "简体中文", "zh-TW": "繁體"}
FAMILY = "D2A Language Names"

site = pathlib.Path(sys.argv[1])
rules = []
for font_dir, chars in LABELS.items():
    css = (site / "fonts" / font_dir / "font.css").read_text(encoding="utf-8")
    # Which slice holds each character.
    by_slice = {}
    for src, ranges in re.findall(r"src: url\(\./([^)]+)\)[^}]*?unicode-range: ([^;]+);", css):
        spans = []
        for r in ranges.split(","):
            lo, _, hi = r.strip()[2:].partition("-")
            spans.append((int(lo, 16), int(hi or lo, 16)))
        for c in chars:
            if any(lo <= ord(c) <= hi for lo, hi in spans):
                by_slice.setdefault(src, set()).add(c)
    missing = set(chars) - set().union(*by_slice.values())
    if missing:
        sys.exit(f"{font_dir}: no slice has {''.join(sorted(missing))}")
    for src, cs in sorted(by_slice.items()):
        font = TTFont(site / "fonts" / font_dir / src)
        if "fvar" in font:
            font = instancer.instantiateVariableFont(font, {"wght": 400})
        options = subset.Options()
        options.flavor = "woff2"
        options.layout_features = []
        options.name_IDs = []
        options.notdef_outline = False
        sub = subset.Subsetter(options)
        sub.populate(text="".join(cs))
        sub.subset(font)
        buf = io.BytesIO()
        font.flavor = "woff2"
        font.save(buf)
        data = base64.b64encode(buf.getvalue()).decode()
        ranges = ",".join(f"U+{ord(c):X}" for c in sorted(cs))
        rules.append(f"@font-face {{ font-family: '{FAMILY}'; font-weight: 100 900; font-display: block; src: url(data:font/woff2;base64,{data}) format('woff2'); unicode-range: {ranges}; }}")

out = site / "fonts" / "labels.css"
out.write_text("/* Language names for the picker, cut from Noto Sans (SIL OFL 1.1). */\n" + "\n".join(rules) + "\n", encoding="utf-8")
print(f"fonts/labels.css: {len(rules)} faces, {out.stat().st_size} bytes")
