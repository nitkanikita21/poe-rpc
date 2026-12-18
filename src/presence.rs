//! Стан -> вміст статусу Discord.

use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, Party, Timestamps};

use crate::config::{Config, Lang, Timer, ZoneNames};
use crate::data::{Kind, resolve_area, resolve_class};
use crate::state::State;

/// Максимум гравців у групі PoE2.
const PARTY_MAX: i32 = 6;

struct Texts {
    menu: &'static str,
    atlas: &'static str,
    map_panel: &'static str,
    act: &'static str,
    level: &'static str,
    area_level: &'static str,
    town: &'static str,
    hideout: &'static str,
    deaths: &'static str,
    wiki: &'static str,
    afk: &'static str,
}

const UK: Texts = Texts {
    menu: "У меню",
    atlas: "Планує маршрут на Атласі",
    map_panel: "Дивиться карту",
    act: "Акт",
    level: "рівень",
    area_level: "рівень зони",
    town: "місто",
    hideout: "сховище",
    deaths: "смертей за сесію",
    wiki: "Зона на вікі",
    afk: "AFK",
};

const EN: Texts = Texts {
    menu: "In menus",
    atlas: "Planning on the Atlas",
    map_panel: "Viewing map",
    act: "Act",
    level: "level",
    area_level: "area level",
    town: "town",
    hideout: "hideout",
    deaths: "deaths this session",
    wiki: "Zone on wiki",
    afk: "AFK",
};

/// `None` — статус треба прибрати.
pub fn build(state: &State, cfg: &Config) -> Option<Activity<'static>> {
    if !state.game_running {
        return None;
    }
    let t = match cfg.lang {
        Lang::Uk => &UK,
        Lang::En => &EN,
    };
    let base = cfg.assets_url.trim_end_matches('/');

    let mut act = Activity::new().activity_type(ActivityType::Playing);
    let mut assets = Assets::new();

    // --- Персонаж: нижній рядок і маленька картинка ---
    let mut char_line = None;
    if let Some(me) = &state.me {
        let class = resolve_class(&me.class);
        char_line = Some(format!("{} · {} {}", me.class, me.level, t.level));
        assets = assets.small_text(format!("{} — {} {}", me.name, me.class, me.level));
        if let Some((slug, _)) = class {
            assets = assets.small_image(format!("{base}/classes/{slug}.png"));
        }
    }

    // --- Зона: верхній рядок, велика картинка, таймер ---
    match &state.area {
        None => {
            act = act.details(t.menu);
            assets = assets.large_image(format!("{base}/zones/atlas.jpg")).large_text("Path of Exile 2");
            if let Some(start) = state.session_started_ms {
                act = act.timestamps(Timestamps::new().start(start));
            }
        }
        Some(area) => {
            let info = resolve_area(&area.id);
            let english = info.english_name.clone();
            let local = area.local_name.clone();
            let name = match cfg.zone_names {
                ZoneNames::Game => local.clone().or(english.clone()),
                ZoneNames::English => english.clone().or(local.clone()),
            }
            .unwrap_or_else(|| area.id.clone());

            let details = match (&state.panel, info.kind) {
                (Some(p), _) if is_atlas(p) => t.atlas.to_string(),
                (Some(p), _) => format!("{}: {p}", t.map_panel),
                (None, Kind::Campaign) => match info.act {
                    Some(n) => format!("{} {n} · {name}", t.act),
                    None => name.clone(),
                },
                (None, Kind::Map) => format!("{name} · {} {}", t.area_level, area.level),
                (None, Kind::Town) => format!("{name} ({})", t.town),
                (None, Kind::Hideout) => format!("{name} ({})", t.hideout),
                (None, Kind::Other) => name.clone(),
            };
            act = act.details(details);

            let mut large_text = match (&local, &english) {
                (Some(l), Some(e)) if l != e => format!("{l} — {e}"),
                _ => name.clone(),
            };
            if state.deaths > 0 {
                large_text.push_str(&format!(" · {}: {}", t.deaths, state.deaths));
            }
            assets = assets.large_image(format!("{base}/zones/{}.jpg", info.img)).large_text(large_text);

            let start = match cfg.timer {
                Timer::Zone => Some(area.entered_at_ms),
                Timer::Session => state.session_started_ms,
            };
            if let Some(start) = start {
                act = act.timestamps(Timestamps::new().start(start));
            }

            if cfg.wiki_button && let Some(e) = &english {
                let url = format!("https://www.poe2wiki.net/wiki/{}", e.replace(' ', "_"));
                act = act.buttons(vec![Button::new(t.wiki.to_string(), url)]);
            }
        }
    }

    let state_line = match (state.afk, char_line) {
        (true, Some(c)) => Some(format!("{} · {c}", t.afk)),
        (true, None) => Some(t.afk.to_string()),
        (false, c) => c,
    };
    if let Some(s) = state_line {
        act = act.state(s);
    }
    if !state.party.is_empty() {
        let size = (state.party.len() as i32 + 1).min(PARTY_MAX);
        act = act.party(Party::new().id("poe2-party").size([size, PARTY_MAX]));
    }
    Some(act.assets(assets))
}

fn is_atlas(panel: &str) -> bool {
    let p = panel.to_lowercase();
    p == "atlas" || p == "атлас"
}
