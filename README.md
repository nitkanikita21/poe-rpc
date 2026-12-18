# poe-rpc

Discord Rich Presence для **Path of Exile 2**. Працює на Linux (Steam/Proton) і Windows.

У статусі видно:

- **зону**: акт і локацію в кампанії, мапу з рівнем зони, місто чи сховище, а також коли відкритий Атлас або карта акту;
- **персонажа**: клас (асцендант) і рівень, портрет класу маленькою картинкою;
- **арт зони**: офіційний loading screen, обрізаний квадратом;
- **таймер** у поточній зоні (або від початку сесії), **розмір групи**, **AFK**, кількість смертей за сесію (у підказці до великої картинки);
- кнопку «Зона на вікі» (її бачать інші, не ти).

Усе оновлюється одразу: лог читається через inotify, щойно гра в нього пише. Discord пропускає не більше 5 оновлень за 20 с; надлишок відкладається й надсилається першим, щойно з'явиться місце.

## Як це працює

1. Гра пише події в `Path of Exile 2/logs/Client.txt`:
   `Generating level 77 area "MapDomicile"`, `[SCENE] Set Source [Domicile]`,
   `: nick (Infernalist) is now level 85`, `has joined the area`, `has been slain`, AFK.
   Розбираються англійська й російська версії клієнта; клас розпізнається будь-якою з 11 мов.
2. `data/areas.json` відображає ID зони в англійську назву, акт, тип і арт (449 зон з poe2wiki).
   Для нових зон, яких ще нема у вікі, арт береться за префіксом акту.
3. Статус надсилається через локальний IPC Discord (`discord-ipc-0`) від імені
   застосунку «Path of Exile 2» (його ID задається в конфігу).
4. Картинки Discord бере за URL з `assets/` цього репозиторію.

## Встановлення

```sh
cargo install --path .
systemctl --user enable --now poe-rpc.service   # після копіювання dist/poe-rpc.service у ~/.config/systemd/user/
```

Конфіг створюється при першому запуску: `~/.config/poe-rpc/config.toml`
(`lang`, `zone_names = game|english`, `timer = zone|session`, `wiki_button`, `log_path`, `client_id`, `assets_url`).

`poe-rpc --force` вважає гру запущеною: так можна перевірити статус без гри.

## Оновлення даних

```sh
python3 -I tools/gen_data.py   # перегенерує data/areas.json і data/classes.json
```

Арти: loading screens і портрети асцендантів з [poe2wiki.net](https://www.poe2wiki.net)
(© Grinding Gear Games), назви класів з [poe2db.tw](https://poe2db.tw).
