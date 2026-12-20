//! Player state, built up from log events.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::data::{Kind, resolve_area};
use crate::parse::{Event, Stamped};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    pub id: String,
    pub level: u32,
    pub seed: u64,
    /// Name in the client language (from `[SCENE] Set Source`), once it arrives.
    pub local_name: Option<String>,
    pub entered_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    pub name: String,
    /// Class in the client language, as in the log.
    pub class: String,
    pub level: u32,
}

/// Counters since the game started.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    pub started_ms: Option<i64>,
    pub deaths: u32,
    pub zone_deaths: u32,
    pub last_death_ms: Option<i64>,
    pub levels_gained: u32,
    pub trades: u32,
    /// Distinct map instances (id + seed) the player entered.
    pub maps: HashSet<(String, u64)>,
    /// Distinct areas (by ID) the player visited.
    pub zones: HashSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub game_running: bool,
    pub area: Option<Area>,
    /// Panel open over the area: "Atlas", "Act 4" etc.
    pub panel: Option<String>,
    /// The player's current character (picked from `chars`).
    pub me: Option<Character>,
    /// Last known state of every character that levelled up (oldest → newest).
    pub chars: Vec<Character>,
    /// Names that joined/left the area — definitely not the player.
    pub others: HashSet<String>,
    /// Character explicitly set in the config (`character`).
    pub pinned: Option<String>,
    pub party: BTreeSet<String>,
    pub afk: bool,
    pub session: Session,
}

impl State {
    /// Applies an event; returns `true` if anything changed.
    pub fn apply(&mut self, s: &Stamped) -> bool {
        let before = self.clone();
        match &s.event {
            Event::LogOpened => {
                // New game launch: reset session data, but keep the character.
                self.area = None;
                self.panel = None;
                self.party.clear();
                self.afk = false;
                self.session = Session { started_ms: Some(s.at_ms), ..Session::default() };
            }
            Event::AreaGenerated { id, level, seed } => {
                // The same instance (portal out and back) keeps the timer, party and area deaths.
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
                if self.session.started_ms.is_some() && self.could_be_me(name) {
                    self.session.levels_gained += 1;
                }
                self.remember(Character { name: name.clone(), class: class.clone(), level: *level });
            }
            Event::Slain { name } => {
                if self.is_me(name) {
                    self.session.deaths += 1;
                    self.session.zone_deaths += 1;
                    self.session.last_death_ms = Some(s.at_ms);
                }
            }
            Event::Joined { name } => {
                self.mark_other(name);
                self.party.insert(name.clone());
            }
            Event::Left { name } => {
                self.mark_other(name);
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

    /// Whether this name could be the player (rather than a party member).
    fn could_be_me(&self, name: &str) -> bool {
        match &self.pinned {
            Some(p) => p == name,
            None => !self.others.contains(name),
        }
    }

    /// Remembers a character (e.g. from the cache or a level-up) and re-picks the player.
    pub fn remember(&mut self, c: Character) {
        self.chars.retain(|x| x.name != c.name);
        self.chars.push(c);
        self.pick_me();
    }

    /// Sets the character from the config (`None` — detect automatically).
    pub fn set_pinned(&mut self, name: Option<String>) {
        self.pinned = name;
        self.pick_me();
    }

    fn mark_other(&mut self, name: &str) {
        if self.others.insert(name.to_string()) {
            self.pick_me();
        }
    }

    fn pick_me(&mut self) {
        self.me = self.chars.iter().rev().find(|c| self.could_be_me(&c.name)).cloned();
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

    #[test]
    fn party_members_are_not_me() {
        let mut s = State::default();
        s.apply(&st(0, Event::LogOpened));
        s.apply(&st(1, Event::LevelUp { name: "me".into(), class: "Infernalist".into(), level: 85 }));
        s.apply(&st(2, Event::Joined { name: "buddy".into() }));
        s.apply(&st(3, Event::LevelUp { name: "buddy".into(), class: "Deadeye".into(), level: 77 }));
        assert_eq!(s.me.as_ref().unwrap().name, "me");
        assert_eq!(s.session.levels_gained, 1);
        s.apply(&st(4, Event::Slain { name: "buddy".into() }));
        assert_eq!(s.session.deaths, 0);

        // A party member levelled up before we ever saw them in the party.
        s.apply(&st(5, Event::LevelUp { name: "late".into(), class: "Monk".into(), level: 50 }));
        assert_eq!(s.me.as_ref().unwrap().name, "late");
        s.apply(&st(6, Event::Joined { name: "late".into() }));
        assert_eq!(s.me.as_ref().unwrap().name, "me");

        s.set_pinned(Some("buddy".into()));
        assert_eq!(s.me.as_ref().unwrap().name, "buddy");
    }
}
