//! Стан гравця, який складається з подій лога.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::data::{Kind, resolve_area};
use crate::parse::{Event, Stamped};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    pub id: String,
    pub level: u32,
    pub seed: u64,
    /// Назва мовою клієнта (з `[SCENE] Set Source`), якщо вже прийшла.
    pub local_name: Option<String>,
    pub entered_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    pub name: String,
    /// Клас мовою клієнта, як у лозі.
    pub class: String,
    pub level: u32,
}

/// Лічильники з моменту запуску гри.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    pub started_ms: Option<i64>,
    pub deaths: u32,
    pub zone_deaths: u32,
    pub last_death_ms: Option<i64>,
    pub levels_gained: u32,
    pub trades: u32,
    /// Різні інстанси мап (id + сід), у які заходив гравець.
    pub maps: HashSet<(String, u64)>,
    /// Різні зони (за ID), у яких побував гравець.
    pub zones: HashSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub game_running: bool,
    pub area: Option<Area>,
    /// Відкрита панель поверх зони: «Atlas», «Акт 4» тощо.
    pub panel: Option<String>,
    pub me: Option<Character>,
    pub party: BTreeSet<String>,
    pub afk: bool,
    pub session: Session,
}

impl State {
    /// Застосовує подію; повертає `true`, якщо щось змінилось.
    pub fn apply(&mut self, s: &Stamped) -> bool {
        let before = self.clone();
        match &s.event {
            Event::LogOpened => {
                // Новий запуск гри: сеансові речі скидаємо, персонажа — ні.
                self.area = None;
                self.panel = None;
                self.party.clear();
                self.afk = false;
                self.session = Session { started_ms: Some(s.at_ms), ..Session::default() };
            }
            Event::AreaGenerated { id, level, seed } => {
                // Той самий інстанс (портал туди-назад) не скидає таймер, групу й смерті в зоні.
                let same = self.area.as_ref().is_some_and(|a| a.id == *id && a.seed == *seed);
                let entered_at_ms = match &self.area {
                    Some(a) if same => a.entered_at_ms,
                    _ => s.at_ms,
                };
                self.area = Some(Area { id: id.clone(), level: *level, seed: *seed, local_name: None, entered_at_ms });
                self.panel = None;
                if !same {
                    self.party.clear();
                    self.session.zone_deaths = 0;
                }
                self.session.started_ms.get_or_insert(s.at_ms);
                self.session.zones.insert(id.clone());
                if resolve_area(id).kind == Kind::Map {
                    self.session.maps.insert((id.clone(), *seed));
                }
            }
            Event::Scene(name) => match &mut self.area {
                Some(a) if a.local_name.is_none() => a.local_name = Some(name.clone()),
                Some(a) if a.local_name.as_deref() == Some(name) => self.panel = None,
                Some(_) => self.panel = Some(name.clone()),
                None => {}
            },
            Event::LevelUp { name, class, level } => {
                if self.session.started_ms.is_some() {
                    self.session.levels_gained += 1;
                }
                self.me = Some(Character { name: name.clone(), class: class.clone(), level: *level });
            }
            Event::Slain { name } => {
                if self.is_me(name) {
                    self.session.deaths += 1;
                    self.session.zone_deaths += 1;
                    self.session.last_death_ms = Some(s.at_ms);
                }
            }
            Event::Joined { name } => {
                if !self.is_me(name) {
                    self.party.insert(name.clone());
                }
            }
            Event::Left { name } => {
                self.party.remove(name);
            }
            Event::Afk(on) => self.afk = *on,
            Event::TradeAccepted => self.session.trades += 1,
        }
        *self != before
    }

    fn is_me(&self, name: &str) -> bool {
        self.me.as_ref().is_some_and(|c| c.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(at_ms: i64, event: Event) -> Stamped {
        Stamped { at_ms, event }
    }

    fn area(id: &str, seed: u64) -> Event {
        Event::AreaGenerated { id: id.into(), level: 70, seed }
    }

    #[test]
    fn scene_naming_and_panels() {
        let mut s = State::default();
        s.apply(&st(1, area("HideoutShoreline", 1)));
        s.apply(&st(1, Event::Scene("Shoreline Hideout".into())));
        assert_eq!(s.area.as_ref().unwrap().local_name.as_deref(), Some("Shoreline Hideout"));
        s.apply(&st(2, Event::Scene("Atlas".into())));
        assert_eq!(s.panel.as_deref(), Some("Atlas"));
        s.apply(&st(3, Event::Scene("Shoreline Hideout".into())));
        assert_eq!(s.panel, None);
    }

    #[test]
    fn same_instance_keeps_timer_and_counts_maps_once() {
        let mut s = State::default();
        s.apply(&st(10, area("MapDomicile", 5)));
        s.apply(&st(20, area("HideoutShoreline", 1)));
        s.apply(&st(30, area("HideoutShoreline", 1)));
        assert_eq!(s.area.as_ref().unwrap().entered_at_ms, 20);
        s.apply(&st(40, area("MapDomicile", 5)));
        s.apply(&st(50, area("MapDomicile", 6)));
        assert_eq!(s.session.maps.len(), 2);
        assert_eq!(s.session.zones.len(), 2);
    }

    #[test]
    fn deaths_party_levels() {
        let mut s = State::default();
        s.apply(&st(0, Event::LogOpened));
        s.apply(&st(1, Event::LevelUp { name: "me".into(), class: "Witch".into(), level: 2 }));
        s.apply(&st(1, Event::LevelUp { name: "me".into(), class: "Witch".into(), level: 3 }));
        s.apply(&st(2, Event::Slain { name: "me".into() }));
        s.apply(&st(2, Event::Slain { name: "other".into() }));
        s.apply(&st(3, Event::Joined { name: "other".into() }));
        assert_eq!((s.session.deaths, s.party.len(), s.session.levels_gained), (1, 1, 2));
        s.apply(&st(4, Event::Left { name: "other".into() }));
        assert!(s.party.is_empty());
    }
}
