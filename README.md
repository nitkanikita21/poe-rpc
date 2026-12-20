# poe-rpc

*[Українською](README.uk.md)*

Discord Rich Presence for **Path of Exile 2**. Built for Linux (Steam / Proton); Windows should work too but is untested.

Your status shows:

- **the area**: act and location in the campaign, map with its area level, town or hideout, and when the Atlas or an act map is open;
- **the character**: class (ascendancy) and level, with the class portrait as the small image;
- **area art**: hideout art, campaign screenshots (144 areas) or the act's loading screen, cropped to a square;
- a **timer** for the current area (or the whole session), **party size**, **AFK**, and session deaths (in the large image tooltip);
- an "Area on wiki" button (visible to others, not to you).

Everything updates instantly: the log is read via inotify as soon as the game writes to it. Discord allows at most 5 updates per 20 s; anything over that is held back and sent as soon as there is room.

## How it works

1. The game writes events to `Path of Exile 2/logs/Client.txt`:
   `Generating level 77 area "MapDomicile"`, `[SCENE] Set Source [Domicile]`,
   `: nick (Infernalist) is now level 85`, `has joined the area`, `has been slain`, AFK.
   English and Russian clients are supported; the class is recognized in any of the 11 client languages.
2. `data/areas.json` maps an area ID to its English name, act, kind and art (449 areas from poe2wiki).
   For new areas not yet on the wiki, the art is chosen by act prefix.
3. Party members (anyone who joins or leaves your area) are never mistaken for you.
4. The status is sent over Discord's local IPC (`discord-ipc-0`) as the
   "Path of Exile 2" application (its ID is set in the config).
5. Discord loads the pictures by URL from this repository's `assets/`.

## Installation

From a [release](https://github.com/nitkanikita21/poe-rpc/releases):

```sh
tar xzf poe-rpc-*-x86_64-linux.tar.gz && cd poe-rpc-*-x86_64-linux
install -Dm755 poe-rpc ~/.local/bin/poe-rpc
install -Dm644 poe-rpc.service ~/.config/systemd/user/poe-rpc.service
sed -i 's|%h/.cargo/bin|%h/.local/bin|' ~/.config/systemd/user/poe-rpc.service
systemctl --user enable --now poe-rpc
```

From source:

```sh
cargo install --git https://github.com/nitkanikita21/poe-rpc
install -Dm644 dist/poe-rpc.service ~/.config/systemd/user/poe-rpc.service
systemctl --user enable --now poe-rpc
```

Logs: `journalctl --user -u poe-rpc -f`.

## Configuration

The config is created on first run at `~/.config/poe-rpc/config.toml`
(full reference in [`config.default.toml`](config.default.toml)). It is **reloaded live**:
save the file and the status updates. If the config has an error, it is printed to the console and the program keeps using the previous version.

Every status field is a template:

```toml
[presence.default]
details = "{zone}"
state   = "{class} · level {level}[ · party {party}]"
large_text = "{zone}[ — {zone_en}][ · ☠ {deaths|death|deaths} this session]"

[presence.map]        # overrides default only on maps
details = "{zone} · level {area_level}"

[presence.hideout]
state = "{class} · level {level}[ · {maps_done|map|maps} this session]"
```

- `{var}` — 30+ variables: area, character, party, session counters (deaths, maps, levels, trades), time, AFK.
- `[ ... ]` — optional part: dropped if a value inside is empty or a counter is 0.
- `{n|map|maps}` — the right word form; `{n|мапа|мапи|мап}` uses Slavic plural rules (1 мапа, 3 мапи, 5 мап).
- Context sections: `campaign`, `map`, `town`, `hideout`, `other`, `menu`, `atlas`, `panel`, `afk`.
  Order: default → context → panel → afk; each later section overrides only the fields it sets.
- `character = "Name"` pins your character if auto-detection picks the wrong one.

`poe-rpc --force` pretends the game is running, so you can test the status without it.

## Updating the data

```sh
python3 -I tools/fetch_art.py  # downloads per-area art and writes data/zone_art.json
python3 -I tools/gen_data.py   # regenerates data/areas.json and data/classes.json
```

Art: loading screens, area screenshots and ascendancy portraits from [poe2wiki.net](https://www.poe2wiki.net),
hideout art and class names from [poe2db.tw](https://poe2db.tw) (© Grinding Gear Games).
