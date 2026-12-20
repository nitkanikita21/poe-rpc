# poe-rpc

*[English](README.md)*

Discord Rich Presence для **Path of Exile 2**. Зроблено для Linux (Steam / Proton); на Windows теж має працювати, але не перевірялось.

У статусі видно:

- **зону**: акт і локацію в кампанії, мапу з рівнем зони, місто чи сховище, а також коли відкритий Атлас або карта акту;
- **персонажа**: клас (асцендант) і рівень, портрет класу маленькою картинкою;
- **арт зони**: арт сховища, скриншот локації кампанії (144 зони) або екран завантаження акту, обрізаний квадратом;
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
3. Напарників (тих, хто заходить або виходить із твоєї зони) програма ніколи не сприймає за тебе.
4. Статус надсилається через локальний IPC Discord (`discord-ipc-0`) від імені
   застосунку «Path of Exile 2» (його ID задається в конфігу).
5. Картинки Discord бере за URL з `assets/` цього репозиторію.

## Встановлення

З [релізу](https://github.com/nitkanikita21/poe-rpc/releases):

```sh
tar xzf poe-rpc-*-x86_64-linux.tar.gz && cd poe-rpc-*-x86_64-linux
install -Dm755 poe-rpc ~/.local/bin/poe-rpc
install -Dm644 poe-rpc.service ~/.config/systemd/user/poe-rpc.service
sed -i 's|%h/.cargo/bin|%h/.local/bin|' ~/.config/systemd/user/poe-rpc.service
systemctl --user enable --now poe-rpc
```

З коду:

```sh
cargo install --git https://github.com/nitkanikita21/poe-rpc
install -Dm644 dist/poe-rpc.service ~/.config/systemd/user/poe-rpc.service
systemctl --user enable --now poe-rpc
```

Логи: `journalctl --user -u poe-rpc -f`.

## Налаштування

Конфіг створюється при першому запуску: `~/.config/poe-rpc/config.toml`
(повна довідка — в [`config.default.toml`](config.default.toml)). Він **перечитується на льоту**:
зберіг файл — статус оновився. Якщо в конфігу помилка, у консолі буде повідомлення, а програма працюватиме далі зі старою версією.

Усі поля статусу задаються шаблонами:

```toml
[presence.default]
details = "{zone}"
state   = "{class} · {level} рівень[ · група {party}]"
large_text = "{zone}[ — {zone_en}][ · ☠ {deaths|смерть|смерті|смертей} за сесію]"

[presence.map]        # перекриває default лише на мапах
details = "{zone} · рівень {area_level}"

[presence.hideout]
state = "{class} · {level}[ · {maps_done|мапа|мапи|мап} за сесію]"
```

- `{змінна}` — понад 30 змінних: зона, персонаж, група, лічильники сесії (смерті, мапи, рівні, угоди), час, AFK.
- `[ ... ]` — необов'язковий шматок: зникає, якщо значення всередині порожнє або лічильник дорівнює 0.
- `{n|форма|форми|форм}` — правильна форма слова (1 мапа, 3 мапи, 5 мап); `{n|map|maps}` — англійською.
- Секції-контексти: `campaign`, `map`, `town`, `hideout`, `other`, `menu`, `atlas`, `panel`, `afk`.
  Порядок: default → контекст → панель → afk; кожна наступна перекриває лише ті поля, які в ній вказані.
- `character = "Нік"` фіксує твого персонажа, якщо автовизначення помилилось.

Шаблони за замовчуванням англійською. Українські приклади вище можна скопіювати у свій конфіг.

`poe-rpc --force` вважає гру запущеною: так можна перевірити статус без гри.

## Оновлення даних

```sh
python3 -I tools/fetch_art.py  # качає арти окремих зон і пише data/zone_art.json
python3 -I tools/gen_data.py   # перегенерує data/areas.json і data/classes.json
```

Арти: екрани завантаження, скриншоти зон і портрети асцендантів з [poe2wiki.net](https://www.poe2wiki.net),
арти сховищ і назви класів з [poe2db.tw](https://poe2db.tw) (© Grinding Gear Games).
