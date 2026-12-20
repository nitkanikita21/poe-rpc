#!/usr/bin/env python3
"""Качає окремі арти для конкретних зон: assets/zones/z_<назва>.jpg + data/zone_art.json (id -> ключ).

  * скриншоти зон з poe2wiki.net («<Name> area screenshot.*») — кампанія, міста;
  * арти сховищ з меню вибору сховища (cdn.poe2db.tw HideoutImages).

gen_data.py потім віддає перевагу цим артам над загальним екраном завантаження.
Запуск: python3 -I tools/fetch_art.py  (з кореня репо; потрібен magick)
"""
import json
import re
import subprocess
import tempfile
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "zones"
WIKI = "https://www.poe2wiki.net/w/api.php"
WIKI_UA = {"User-Agent": "poe-rpc/0.1"}  # браузерний UA Anubis не пускає
WEB_UA = {"User-Agent": "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0"}
HIDEOUT_PAGE = "https://poe2db.tw/us/Hideout"
SIZE = 512


def get(url: str, headers: dict, timeout: int = 60) -> bytes:
    return urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=timeout).read()


def wiki(**q) -> dict:
    q |= {"format": "json"}
    return json.loads(get(WIKI + "?" + urllib.parse.urlencode(q), WIKI_UA))


def norm(name: str) -> str:
    return re.sub(r"[^a-z0-9]", "", name.lower())


def convert(data: bytes, dst: Path) -> None:
    """Центральний квадрат, трохи світліше (скриншоти темні), JPEG."""
    with tempfile.NamedTemporaryFile() as f:
        f.write(data)
        f.flush()
        subprocess.run(
            ["magick", f.name, "-gravity", "center", "-crop", "%[fx:min(w,h)]x%[fx:min(w,h)]+0+0", "+repage",
             "-resize", f"{SIZE}x{SIZE}", "-modulate", "118,112", "-quality", "86", str(dst)],
            check=True,
        )


def wiki_screenshots() -> dict[str, str]:
    """норм. назва зони -> URL файлу (перший знайдений, без «… 2»)."""
    titles, off = [], 0
    while True:
        d = wiki(action="query", list="search", srsearch='"area screenshot"', srnamespace=6, srlimit=50, sroffset=off)
        titles += [i["title"] for i in d["query"]["search"]]
        if "continue" not in d:
            break
        off = d["continue"]["sroffset"]
    titles = [t for t in titles if re.search(r" area screenshot\.\w+$", t)]
    urls = {}
    for i in range(0, len(titles), 50):
        d = wiki(action="query", titles="|".join(titles[i:i + 50]), prop="imageinfo", iiprop="url")
        for p in d["query"]["pages"].values():
            if p.get("imageinfo"):
                urls[p["title"]] = p["imageinfo"][0]["url"]
    out = {}
    for t, u in sorted(urls.items()):
        name = t.removeprefix("File:").rsplit(" area screenshot", 1)[0]
        out.setdefault(norm(name), u)
    return out


def hideout_images() -> dict[str, str]:
    """норм. назва сховища -> URL арту з poe2db."""
    html = get(HIDEOUT_PAGE, WEB_UA).decode()
    urls = set(re.findall(r'https://cdn\.poe2db\.tw/image/Art/2DArt/UIImages/InGame/Hideout/HideoutImages/(\w+)\.webp', html))
    out = {}
    for stem in urls:
        # ShorelineHideout -> shorelinehideout
        out[norm(stem)] = f"https://cdn.poe2db.tw/image/Art/2DArt/UIImages/InGame/Hideout/HideoutImages/{stem}.webp"
    return out


def main() -> None:
    rows = json.loads((ROOT / "data" / "wiki_areas.json").read_text())
    shots = wiki_screenshots()
    hideouts = hideout_images()
    print(f"скриншотів: {len(shots)}, сховищ: {len(hideouts)}")

    jobs: dict[str, list[str]] = {}  # url -> [area id]
    for r in rows:
        aid, name = r["id"], r.get("name") or ""
        n = norm(name)
        url = None
        if r.get("is hideout area") == "1":
            # «Shoreline Hideout» або id «HideoutShoreline» -> shorelinehideout
            alt = norm(re.sub(r"^Hideout", "", aid) + "Hideout")
            url = hideouts.get(n) or hideouts.get(alt)
        url = url or shots.get(n)
        if url:
            jobs.setdefault(url, []).append(aid)

    art, done = {}, 0
    for url, ids in sorted(jobs.items()):
        stem = re.sub(r"_area_screenshot$", "", url.rsplit("/", 1)[-1].rsplit(".", 1)[0])
        key = "z_" + re.sub(r"_+", "_", re.sub(r"[^a-z0-9]", "_", stem.lower())).strip("_")
        dst = OUT / f"{key}.jpg"
        if not dst.exists():
            headers = WIKI_UA if "poe2wiki" in url else WEB_UA
            try:
                convert(get(url, headers, timeout=120), dst)
            except Exception as e:  # noqa: BLE001
                print(f"!! {url}: {e}")
                continue
            done += 1
        for aid in ids:
            art[aid] = key
    (ROOT / "data" / "zone_art.json").write_text(json.dumps(art, indent=0, sort_keys=True))
    print(f"нових файлів: {done}, зон з окремим артом: {len(art)}")

if __name__ == "__main__":
    main()
