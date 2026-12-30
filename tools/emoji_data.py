#!/usr/bin/env python3
"""Writes crates/app/data/emoji/emoji.tsv, the emoji of the built-in emoji panel.

    python3 tools/emoji_data.py <emoji-test.txt> <annotations/en.xml>

The first file is Unicode's (https://unicode.org/Public/emoji/), in keyboard order; the second is
CLDR's, with the search words. Left out: skin tones, and emoji newer than `NEWEST`, which many
systems' fonts do not draw yet. A line is `emoji<TAB>name<TAB>search words`; `#` starts a group.
"""
import re
import sys
import xml.etree.ElementTree as xml
from pathlib import Path

NEWEST = 15.0
TITLES = {
    "Smileys & Emotion": "Smileys", "People & Body": "People", "Animals & Nature": "Nature",
    "Food & Drink": "Food", "Travel & Places": "Travel", "Activities": "Activities",
    "Objects": "Objects", "Symbols": "Symbols", "Flags": "Flags",
}
OUT = Path(__file__).parent.parent / "crates/app/data/emoji/emoji.tsv"


def main(test, annotations):
    words = {}
    for a in xml.parse(annotations).iter("annotation"):
        if a.get("type") != "tts":
            words[a.get("cp")] = [w.strip() for w in a.text.split("|")]
    lines, title = [], None
    for line in Path(test).read_text(encoding="utf-8").splitlines():
        if line.startswith("# group: "):
            title = TITLES.get(line.removeprefix("# group: "))
            if title:
                lines.append(f"#{title}")
        m = re.match(r"([0-9A-F ]+?)\s*; fully-qualified\s+# \S+ E([\d.]+) (.+)", line)
        if not m or not title or float(m[2]) > NEWEST:
            continue
        points = [int(p, 16) for p in m[1].split()]
        if any(0x1F3FB <= p <= 0x1F3FF for p in points):
            continue
        emoji = "".join(map(chr, points))
        extra = words.get(emoji.replace("\ufe0f", ""), [])
        lines.append(f"{emoji}\t{m[3]}\t{' '.join(w for w in extra if w != m[3])}".rstrip())
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")


main(*sys.argv[1:])
