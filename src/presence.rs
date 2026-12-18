//! Стан + шаблони з конфігу -> вміст статусу Discord.

use chrono::Local;
use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, Party, Timestamps};

use crate::config::{Config, Fields, Timer};
use crate::data::{Kind, resolve_area, resolve_class};
use crate::parse::now_ms;
use crate::state::State;
use crate::template::{Var, Vars, render};

/// Максимум гравців у групі PoE2.
const PARTY_MAX: u32 = 6;
/// `None` — статус треба прибрати. Викликається кожні ≤2 с; змінні часу
/// (`{zone_time}`, `{clock}`…) оновлюються самі, а дедуплікація в `discord.rs`
/// шле в Discord лише реальні зміни.
pub fn build(state: &State, cfg: &Config) -> Option<Activity<'static>> {
    if !state.game_running {
        return None;
    }
    let vars = vars(state, cfg);
    let fields = select_fields(state, cfg);
    let r = |tpl: &Option<String>| -> Option<String> {
        Some(render(tpl.as_deref()?, &vars)).filter(|t| !t.is_empty())
    };

    let mut act = Activity::new().activity_type(ActivityType::Playing);
    if let Some(d) = r(&fields.details).and_then(fit_text) {
        act = act.details(d);
    }
    if let Some(s) = r(&fields.state).and_then(fit_text) {
        act = act.state(s);
    }

    let mut assets = Assets::new();
    if let Some(u) = r(&fields.large_image).filter(|u| is_url(u)) {
        assets = assets.large_image(u);
    }
    if let Some(t) = r(&fields.large_text).and_then(fit_text) {
        assets = assets.large_text(t);
    }
    if let Some(u) = r(&fields.small_image).filter(|u| is_url(u)) {
        assets = assets.small_image(u);
    }
    if let Some(t) = r(&fields.small_text).and_then(fit_text) {
        assets = assets.small_text(t);
    }
    act = act.assets(assets);

    let buttons: Vec<Button<'static>> = fields
        .buttons
        .iter()
        .flatten()
        .filter_map(|b| {
            let label = r(&Some(b.label.clone()))?;
            let url = r(&Some(b.url.clone())).filter(|u| is_url(u))?;
            Some(Button::new(truncate(&label, 32), url))
        })
        .take(2)
        .collect();
    act = act.buttons(buttons);

    let start = match fields.timer.unwrap_or(Timer::Zone) {
        Timer::Zone => state.area.as_ref().map(|a| a.entered_at_ms).or(state.session.started_ms),
        Timer::Session => state.session.started_ms,
        Timer::None => None,
    };
    if let Some(start) = start {
        act = act.timestamps(Timestamps::new().start(start));
    }
    if !state.party.is_empty() {
        let size = (state.party.len() as u32 + 1).min(PARTY_MAX);
        act = act.party(Party::new().id("poe2-party").size([size as i32, PARTY_MAX as i32]));
    }
    Some(act)
}

/// Шари шаблонів: default → контекст → панель → AFK.
fn select_fields(state: &State, cfg: &Config) -> Fields {
    let p = &cfg.presence;
    let mut f = p.default.clone();
    let ctx = match &state.area {
        None => &p.menu,
        Some(a) => match resolve_area(&a.id).kind {
            Kind::Campaign => &p.campaign,
            Kind::Map => &p.map,
            Kind::Town => &p.town,
            Kind::Hideout => &p.hideout,
            Kind::Other => &p.other,
        },
    };
    f = ctx.over(&f);
    if let Some(panel) = &state.panel {
        f = if is_atlas(panel) { p.atlas.over(&f) } else { p.panel.over(&f) };
    }
    if state.afk {
        f = p.afk.over(&f);
    }
    f
}

fn vars(state: &State, cfg: &Config) -> Vars {
    let base = cfg.assets_url.trim_end_matches('/').to_string();
    let now = now_ms();
    let s = &state.session;
    let mut v = Vars::new();

    // Зона
    let area = state.area.as_ref();
    let info = area.map(|a| resolve_area(&a.id));
    let english = info.as_ref().and_then(|i| i.english_name.clone());
    let local = area.and_then(|a| a.local_name.clone());
    let zone = local.clone().or(english.clone()).or(area.map(|a| a.id.clone()));
    let zone_en = english.clone().filter(|e| Some(e) != zone.as_ref());
    v.insert("zone", Var::opt(zone));
    v.insert("zone_en", Var::opt(zone_en));
    v.insert("zone_id", Var::opt(area.map(|a| a.id.clone())));
    v.insert(
        "zone_kind",
        Var::opt(info.as_ref().map(|i| {
            match i.kind {
                Kind::Campaign => "кампанія",
                Kind::Map => "мапа",
                Kind::Town => "місто",
                Kind::Hideout => "сховище",
                Kind::Other => "інше",
            }
        })),
    );
    v.insert("act", Var::opt(info.as_ref().and_then(|i| i.act).map(|n| n.to_string())));
    v.insert("area_level", Var::opt(area.map(|a| a.level.to_string())));
    v.insert("panel", Var::opt(state.panel.clone()));
    v.insert(
        "wiki_url",
        Var::opt(english.as_ref().map(|e| format!("https://www.poe2wiki.net/wiki/{}", e.replace(' ', "_")))),
    );
    v.insert("zone_img", Var::opt(info.as_ref().map(|i| format!("{base}/zones/{}.jpg", i.img))));

    // Персонаж
    let me = state.me.as_ref();
    let class = me.and_then(|c| resolve_class(&c.class));
    v.insert("char", Var::opt(me.map(|c| c.name.clone())));
    v.insert("class", Var::opt(me.map(|c| c.class.clone())));
    v.insert("class_en", Var::opt(class.map(|c| c.1.to_string()).or(me.map(|c| c.class.clone()))));
    v.insert("level", Var::opt(me.map(|c| c.level.to_string())));
    v.insert("class_img", Var::opt(class.map(|c| format!("{base}/classes/{}.png", c.0))));

    // Група
    let size = state.party.len() as u32 + 1;
    v.insert("party", Var::opt((size > 1).then(|| format!("{}/{PARTY_MAX}", size.min(PARTY_MAX)))));
    v.insert("party_size", Var::count(size));
    v.insert("party_max", Var::count(PARTY_MAX));
    v.insert("party_names", Var::text(state.party.iter().cloned().collect::<Vec<_>>().join(", ")));

    // Сесія
    v.insert("deaths", Var::count(s.deaths));
    v.insert("zone_deaths", Var::count(s.zone_deaths));
    v.insert("levels_gained", Var::count(s.levels_gained));
    v.insert("maps_done", Var::count(s.maps.len() as u32));
    v.insert("zones_visited", Var::count(s.zones.len() as u32));
    v.insert("trades", Var::count(s.trades));

    // Час
    v.insert("zone_time", Var::opt(area.map(|a| duration(now - a.entered_at_ms))));
    v.insert("session_time", Var::opt(s.started_ms.map(|t| duration(now - t))));
    v.insert("last_death_ago", Var::opt(s.last_death_ms.map(|t| duration(now - t))));
    v.insert("clock", Var::text(Local::now().format("%H:%M").to_string()));

    // Інше
    v.insert("afk", Var::opt(state.afk.then_some("AFK")));
    v.insert("game", Var::text("Path of Exile 2"));
    v.insert("assets", Var::text(base));
    v
}

fn duration(ms: i64) -> String {
    let mins = (ms.max(0) / 60_000) as u64;
    match mins {
        0 => "<1 хв".into(),
        m if m < 60 => format!("{m} хв"),
        m => format!("{} год {:02} хв", m / 60, m % 60),
    }
}

fn is_atlas(panel: &str) -> bool {
    let p = panel.to_lowercase();
    p == "atlas" || p == "атлас"
}

fn is_url(s: &str) -> bool {
    s.starts_with("https://") || s.starts_with("http://")
}

/// Discord приймає текстові поля довжиною 2..=128 символів.
fn fit_text(s: String) -> Option<String> {
    (s.chars().count() >= 2).then(|| truncate(&s, 128))
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}
