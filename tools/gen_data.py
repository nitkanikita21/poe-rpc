#!/usr/bin/env python3
"""Generates data/areas.json and data/classes.json, which are embedded in the binary.

Inputs:
  data/wiki_areas.json      — dump of the `areas` cargo table from poe2wiki.net
  data/class_names_raw.json — class names in every client language (from poe2db.tw)
  data/zone_art.json        — per-area art (from tools/fetch_art.py)
  assets/zones/*.jpg        — square area art

Run: python3 -I tools/gen_data.py  (from the repo root)
"""
import json
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"


def ls_key(page: str | None) -> str | None:
    """'File:AtlasLoadingScreen loading screen.png' -> 'atlas'."""
    if not page:
        return None
    stem = page.removeprefix("File:").replace(" loading screen", "").rsplit(".", 1)[0]
    stem = re.sub(r"LoadingScreen$", "", stem)
    stem = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", stem)
    stem = re.sub(r"([A-Z])([A-Z][a-z])", r"\1_\2", stem)
    return stem.lower()


def main() -> None:
    have = {p.stem for p in (ROOT / "assets" / "zones").glob("*.jpg")}
    rows = json.loads((DATA / "wiki_areas.json").read_text())
    zone_art = json.loads((DATA / "zone_art.json").read_text())

    areas = {}
    by_prefix: dict[str, Counter] = {}
    for r in rows:
        aid = r["id"]
        if r.get("is town area") == "1":
            kind = "town"
        elif r.get("is hideout area") == "1":
            kind = "hideout"
        elif r.get("is map area") == "1":
            kind = "map"
        elif re.match(r"^(G|C_G)\d", aid):
            kind = "campaign"
        else:
            kind = "other"
        img = ls_key(r.get("loading screen"))
        if img not in have:
            img = None
        areas[aid] = {
            "name": r.get("name") or aid,
            "act": int(r["act"]) if (r.get("act") or "").isdigit() else None,
            "kind": kind,
            "img": img,
        }
        m = re.match(r"^(G\d+)_", aid)
        if m and img:
            by_prefix.setdefault(m.group(1), Counter())[img] += 1
        # Per-area art takes priority over the generic loading screen.
        if zone_art.get(aid) in have:
            areas[aid]["img"] = zone_art[aid]

    # Most common art for each act prefix (G1_, G2_, …) — a fallback for
    # new areas that are not on the wiki yet.
    prefix_img = {p: c.most_common(1)[0][0] for p, c in sorted(by_prefix.items())}

    out = {"areas": areas, "prefix_img": prefix_img}
    (DATA / "areas.json").write_text(json.dumps(out, ensure_ascii=False, indent=0, sort_keys=True))

    raw = json.loads((DATA / "class_names_raw.json").read_text())
    # localized name (any language) -> image slug
    names = {}
    for slug, langs in raw.items():
        key = slug.lower()
        for name in set(langs.values()) | {slug.replace("_", " ")}:
            names[name.casefold()] = key
    english = {slug.lower(): langs.get("us", slug.replace("_", " ")) for slug, langs in raw.items()}
    (DATA / "classes.json").write_text(
        json.dumps({"names": names, "english": english}, ensure_ascii=False, indent=0, sort_keys=True)
    )
    print(f"areas: {len(areas)}, prefixes: {prefix_img}, class names: {len(names)}")


if __name__ == "__main__":
    main()
