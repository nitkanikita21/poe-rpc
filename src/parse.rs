//! Parsing `Client.txt` lines into events.
//!
//! Line format:
//! `2026/12/18 19:53:15 17210117 2caa05ff [DEBUG Client 316] <message>`
//! System chat messages start with `: ` (unlike player chat, which has `#`, `@`,
//! `$` etc. plus a name before the colon), so players typing something like
//! "X has joined the area." in chat are not treated as events.

use std::sync::LazyLock;

use chrono::{Local, NaiveDateTime, TimeZone};
use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The game (re)started and opened a new log session.
    LogOpened,
    /// The game generated an area: internal ID, level and instance seed
    /// (same seed = same instance, e.g. returning through a portal).
    AreaGenerated { id: String, level: u32, seed: u64 },
    /// `[SCENE] Set Source [...]`: the first one after generation is the area name
    /// in the client language, later ones are open panels (Atlas, act map).
    Scene(String),
    LevelUp { name: String, class: String, level: u32 },
    Slain { name: String },
    Joined { name: String },
    Left { name: String },
    Afk(bool),
    TradeAccepted,
}

/// An event with its log timestamp (unix, milliseconds).
#[derive(Debug, Clone)]
pub struct Stamped {
    pub at_ms: i64,
    pub event: Event,
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}

re!(LINE, r"^(\d{4}/\d\d/\d\d \d\d:\d\d:\d\d) \d+ [0-9a-f]+ \[[A-Z]+ Client \d+\] (.*)$");
re!(GENERATING, r#"^Generating level (\d+) area "([^"]+)"(?: with seed (\d+))?"#);
re!(SCENE, r"^\[SCENE\] Set Source \[(.*)\]$");
// «: Name (Class) is now level 85» / «: Name (Класс) достигает 85 уровня» /
// other languages: name without spaces, class in parentheses, level number later.
re!(LEVEL, r"^: (\S+) \(([^()]+)\) \D*?(\d{1,3})\D*$");
re!(SLAIN, r"^: (\S+) (?:has been slain|был повержен|была повержена)\.$");
re!(JOINED, r"^: (\S+) (?:has joined the area|присоединил(?:ся|ась))\.$");
re!(LEFT, r"^: (\S+) (?:has left the area|покинул(?:а)? область)\.$");
re!(AFK, r#"^: (?:AFK mode is now (ON|OFF)|Режим "отошёл" (включён|выключен))"#);

pub fn parse_line(line: &str) -> Option<Stamped> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.contains("***** LOG FILE OPENING *****") {
        let at_ms = line.get(..19).and_then(parse_ts).unwrap_or_else(now_ms);
        return Some(Stamped { at_ms, event: Event::LogOpened });
    }
    let caps = LINE.captures(line)?;
    let at_ms = parse_ts(&caps[1]).unwrap_or_else(now_ms);
    let msg = caps.get(2)?.as_str();
    let event = parse_message(msg)?;
    Some(Stamped { at_ms, event })
}

fn parse_message(msg: &str) -> Option<Event> {
    if let Some(c) = GENERATING.captures(msg) {
        let seed = c.get(3).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
        return Some(Event::AreaGenerated { id: c[2].to_string(), level: c[1].parse().ok()?, seed });
    }
    if let Some(c) = SCENE.captures(msg) {
        let s = c[1].trim();
        if s.is_empty() || s == "(null)" || s == "(unknown)" {
            return None;
        }
        return Some(Event::Scene(s.to_string()));
    }
    if !msg.starts_with(": ") {
        return None;
    }
    if let Some(c) = AFK.captures(msg) {
        let on = c.get(1).map(|m| m.as_str() == "ON").or(c.get(2).map(|m| m.as_str() == "включён"));
        return Some(Event::Afk(on?));
    }
    if msg == ": Trade accepted." || msg == ": Сделка совершена." {
        return Some(Event::TradeAccepted);
    }
    if let Some(c) = SLAIN.captures(msg) {
        return Some(Event::Slain { name: c[1].to_string() });
    }
    if let Some(c) = JOINED.captures(msg) {
        return Some(Event::Joined { name: c[1].to_string() });
    }
    if let Some(c) = LEFT.captures(msg) {
        return Some(Event::Left { name: c[1].to_string() });
    }
    if let Some(c) = LEVEL.captures(msg) {
        let level: u32 = c[3].parse().ok()?;
        if (1..=100).contains(&level) {
            return Some(Event::LevelUp { name: c[1].to_string(), class: c[2].to_string(), level });
        }
    }
    None
}

fn parse_ts(s: &str) -> Option<i64> {
    let naive = NaiveDateTime::parse_from_str(s, "%Y/%m/%d %H:%M:%S").ok()?;
    Some(Local.from_local_datetime(&naive).earliest()?.timestamp_millis())
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(line: &str) -> Option<Event> {
        parse_line(line).map(|s| s.event)
    }

    const P: &str = "2026/12/18 19:53:15 17210117 2caa05ff [DEBUG Client 316] ";
    const I: &str = "2026/12/18 19:53:15 17210117 3ef23181 [INFO Client 316] ";

    #[test]
    fn area_and_scene() {
        assert_eq!(
            ev(&format!(r#"{P}Generating level 77 area "MapDomicile" with seed 2957228694"#)),
            Some(Event::AreaGenerated { id: "MapDomicile".into(), level: 77, seed: 2957228694 })
        );
        assert_eq!(ev(&format!("{I}[SCENE] Set Source [Domicile]")), Some(Event::Scene("Domicile".into())));
        assert_eq!(ev(&format!("{I}[SCENE] Set Source [(null)]")), None);
    }

    #[test]
    fn level_up_both_langs() {
        assert_eq!(
            ev(&format!("{I}: nitkanikita (Infernalist) is now level 85")),
            Some(Event::LevelUp { name: "nitkanikita".into(), class: "Infernalist".into(), level: 85 })
        );
        assert_eq!(
            ev(&format!("{I}: nitkanikita (Инферналист) достигает 86 уровня")),
            Some(Event::LevelUp { name: "nitkanikita".into(), class: "Инферналист".into(), level: 86 })
        );
    }

    #[test]
    fn party_death_afk() {
        assert_eq!(ev(&format!("{I}: nitkanikita был повержен.")), Some(Event::Slain { name: "nitkanikita".into() }));
        assert_eq!(ev(&format!("{I}: qkees has joined the area.")), Some(Event::Joined { name: "qkees".into() }));
        assert_eq!(ev(&format!("{I}: MrBacer покинул область.")), Some(Event::Left { name: "MrBacer".into() }));
        assert_eq!(ev(&format!("{I}: Вы не можете присоединиться к уже начатому испытанию.")), None);
        assert_eq!(ev(&format!(r#"{I}: Режим "отошёл" включён. Авто-ответ "Игрок отошёл"."#)), Some(Event::Afk(true)));
        assert_eq!(ev(&format!("{I}: AFK mode is now OFF.")), Some(Event::Afk(false)));
        assert_eq!(ev(&format!("{I}: Сделка совершена.")), Some(Event::TradeAccepted));
    }

    #[test]
    fn player_chat_is_ignored() {
        assert_eq!(ev(&format!("{I}#qkees: lol has joined the area.")), None);
        assert_eq!(ev(&format!("{I}@From qkees: hi (Witch) 85")), None);
    }

    #[test]
    fn log_opening() {
        assert_eq!(ev("2026/12/18 15:37:35 ***** LOG FILE OPENING *****"), Some(Event::LogOpened));
    }
}
