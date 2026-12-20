//! Вшиті дані: зони з poe2wiki і назви класів усіма мовами клієнта
//! (генеруються `tools/gen_data.py`).

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Town,
    Hideout,
    Map,
    Campaign,
    Other,
}

#[derive(Debug, Deserialize)]
pub struct AreaInfo {
    pub name: String,
    pub act: Option<u32>,
    pub kind: Kind,
    pub img: Option<String>,
}

#[derive(Deserialize)]
struct AreasFile {
    areas: HashMap<String, AreaInfo>,
    prefix_img: HashMap<String, String>,
}

#[derive(Deserialize)]
struct ClassesFile {
    names: HashMap<String, String>,
    english: HashMap<String, String>,
}

static AREAS: LazyLock<AreasFile> =
    LazyLock::new(|| serde_json::from_str(include_str!("../data/areas.json")).expect("areas.json"));
static CLASSES: LazyLock<ClassesFile> =
    LazyLock::new(|| serde_json::from_str(include_str!("../data/classes.json")).expect("classes.json"));

/// Що ми знаємо про зону, з фолбеками для зон, яких ще нема у вікі.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub english_name: Option<String>,
    pub act: Option<u32>,
    pub kind: Kind,
    pub img: &'static str,
}

pub fn resolve_area(id: &str) -> Resolved {
    // AREAS — static, тож усі посилання на нього `'static`.
    let known: Option<&'static AreaInfo> = AREAS.areas.get(id);
    let kind = known.map(|a| a.kind).unwrap_or_else(|| guess_kind(id));
    let act = known.and_then(|a| a.act).or_else(|| act_from_id(id));
    let img = known
        .and_then(|a| a.img.as_deref())
        .unwrap_or_else(|| fallback_img(id));
    Resolved { english_name: known.map(|a| a.name.clone()), act, kind, img }
}

fn guess_kind(id: &str) -> Kind {
    if id.starts_with("Hideout") {
        Kind::Hideout
    } else if id.starts_with("Map") {
        Kind::Map
    } else if id.ends_with("_town") {
        Kind::Town
    } else if act_from_id(id).is_some() {
        Kind::Campaign
    } else {
        Kind::Other
    }
}

/// `G3_10_Airlock` -> 3, `C_G2_5` -> 2.
fn act_from_id(id: &str) -> Option<u32> {
    let rest = id.strip_prefix("C_").unwrap_or(id).strip_prefix('G')?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if rest[digits.len()..].starts_with('_') { digits.parse().ok() } else { None }
}

fn fallback_img(id: &str) -> &'static str {
    if let Some(act) = act_from_id(id)
        && let Some(img) = AREAS.prefix_img.get(&format!("G{act}"))
    {
        return img.as_str();
    }
    let lower = id.to_ascii_lowercase();
    const BY_KEYWORD: [(&str, &str); 5] = [
        ("sanctum", "trialof_sekhemas"),
        ("abyss", "abyssal"),
        ("breach", "breach_hub"),
        ("delirium", "delirium_hub"),
        ("ritual", "ritual_hub"),
    ];
    BY_KEYWORD.iter().find(|(k, _)| lower.contains(k)).map_or("atlas", |(_, img)| img)
}

/// Локалізована назва класу з лога -> (slug картинки, англійська назва).
pub fn resolve_class(name: &str) -> Option<(&'static str, &'static str)> {
    let slug = CLASSES.names.get(&name.to_lowercase())?;
    let english = CLASSES.english.get(slug).map(String::as_str).unwrap_or(slug.as_str());
    Some((slug.as_str(), english))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas() {
        let a = resolve_area("G1_town");
        assert_eq!((a.kind, a.act, a.img), (Kind::Town, Some(1), "z_clearfell_encampment"));
        let m = resolve_area("MapDomicileUnknownNew");
        assert_eq!((m.kind, m.img), (Kind::Map, "atlas"));
        let n = resolve_area("G5_99_new");
        assert_eq!((n.kind, n.act), (Kind::Campaign, Some(5)));
        assert_eq!(resolve_area("HideoutShoreline").kind, Kind::Hideout);
    }

    #[test]
    fn classes() {
        assert_eq!(resolve_class("Инферналист"), Some(("infernalist", "Infernalist")));
        assert_eq!(resolve_class("Infernalist"), Some(("infernalist", "Infernalist")));
        assert_eq!(resolve_class("Ведьма"), Some(("witch", "Witch")));
        assert_eq!(resolve_class("Martial Artist").map(|c| c.0), Some("martial_artist"));
    }
}
