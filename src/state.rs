//! Стан гравця, який складається з подій лога.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::parse::{Event, Stamped};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    pub id: String,
    pub level: u32,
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub game_running: bool,
    pub area: Option<Area>,
    /// Відкрита панель поверх зони: «Atlas», «Акт 4» тощо.
    pub panel: Option<String>,
    pub me: Option<Character>,
    pub party: BTreeSet<String>,
    pub deaths: u32,
    pub afk: bool,
    pub session_started_ms: Option<i64>,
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
                self.deaths = 0;
                self.afk = false;
                self.session_started_ms = Some(s.at_ms);
            }
            Event::AreaGenerated { id, level } => {
                let same = self.area.as_ref().is_some_and(|a| a.id == *id);
                // Повторний вхід у ту саму зону (портал туди-назад) не скидає таймер.
                let entered_at_ms = match &self.area {
                    Some(a) if same => a.entered_at_ms,
                    _ => s.at_ms,
                };
                self.area = Some(Area { id: id.clone(), level: *level, local_name: None, entered_at_ms });
                self.panel = None;
                if !same {
                    self.party.clear();
                }
                self.session_started_ms.get_or_insert(s.at_ms);
            }
            Event::Scene(name) => match &mut self.area {
                Some(a) if a.local_name.is_none() => a.local_name = Some(name.clone()),
                Some(a) if a.local_name.as_deref() == Some(name) => self.panel = None,
                Some(_) => self.panel = Some(name.clone()),
                None => {}
            },
            Event::LevelUp { name, class, level } => {
                self.me = Some(Character { name: name.clone(), class: class.clone(), level: *level });
            }
            Event::Slain { name } => {
                if self.is_me(name) {
                    self.deaths += 1;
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

    #[test]
    fn scene_naming_and_panels() {
        let mut s = State::default();
        s.apply(&st(1, Event::AreaGenerated { id: "HideoutShoreline".into(), level: 65 }));
        s.apply(&st(1, Event::Scene("Shoreline Hideout".into())));
        assert_eq!(s.area.as_ref().unwrap().local_name.as_deref(), Some("Shoreline Hideout"));
        s.apply(&st(2, Event::Scene("Atlas".into())));
        assert_eq!(s.panel.as_deref(), Some("Atlas"));
        s.apply(&st(3, Event::Scene("Shoreline Hideout".into())));
        assert_eq!(s.panel, None);
    }

    #[test]
    fn same_area_keeps_timer() {
        let mut s = State::default();
        s.apply(&st(10, Event::AreaGenerated { id: "MapDomicile".into(), level: 77 }));
        s.apply(&st(20, Event::AreaGenerated { id: "HideoutShoreline".into(), level: 65 }));
        s.apply(&st(30, Event::AreaGenerated { id: "HideoutShoreline".into(), level: 65 }));
        assert_eq!(s.area.unwrap().entered_at_ms, 20);
    }

    #[test]
    fn deaths_and_party() {
        let mut s = State::default();
        s.apply(&st(1, Event::LevelUp { name: "me".into(), class: "Witch".into(), level: 2 }));
        s.apply(&st(2, Event::Slain { name: "me".into() }));
        s.apply(&st(2, Event::Slain { name: "other".into() }));
        s.apply(&st(3, Event::Joined { name: "other".into() }));
        assert_eq!((s.deaths, s.party.len()), (1, 1));
        s.apply(&st(4, Event::Left { name: "other".into() }));
        assert!(s.party.is_empty());
    }
}
