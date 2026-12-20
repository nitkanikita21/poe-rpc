use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::Deserialize;

/// Конфіг за замовчуванням — водночас документація. Із нього ж беруться
/// дефолти для полів, яких нема у файлі користувача.
pub const DEFAULT_CONFIG: &str = include_str!("../config.default.toml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Timer {
    /// Скільки часу в поточній зоні.
    Zone,
    /// Скільки часу з запуску гри.
    Session,
    /// Без таймера.
    None,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ButtonTpl {
    pub label: String,
    pub url: String,
}

/// Поля статусу; у контекстних секціях усі необов'язкові й перекривають `default`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub details: Option<String>,
    pub state: Option<String>,
    pub large_image: Option<String>,
    pub large_text: Option<String>,
    pub small_image: Option<String>,
    pub small_text: Option<String>,
    pub timer: Option<Timer>,
    pub buttons: Option<Vec<ButtonTpl>>,
}

impl Fields {
    /// `self` поверх `base`.
    pub fn over(&self, base: &Fields) -> Fields {
        Fields {
            details: self.details.clone().or_else(|| base.details.clone()),
            state: self.state.clone().or_else(|| base.state.clone()),
            large_image: self.large_image.clone().or_else(|| base.large_image.clone()),
            large_text: self.large_text.clone().or_else(|| base.large_text.clone()),
            small_image: self.small_image.clone().or_else(|| base.small_image.clone()),
            small_text: self.small_text.clone().or_else(|| base.small_text.clone()),
            timer: self.timer.or(base.timer),
            buttons: self.buttons.clone().or_else(|| base.buttons.clone()),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Presence {
    pub default: Fields,
    pub campaign: Fields,
    pub map: Fields,
    pub town: Fields,
    pub hideout: Fields,
    pub other: Fields,
    pub atlas: Fields,
    pub panel: Fields,
    pub menu: Fields,
    pub afk: Fields,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    client_id: Option<String>,
    assets_url: Option<String>,
    log_path: Option<PathBuf>,
    character: Option<String>,
    #[serde(default)]
    presence: Presence,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub client_id: String,
    pub assets_url: String,
    pub log_path: Option<PathBuf>,
    /// Ім'я свого персонажа; `None` — визначати з лога.
    pub character: Option<String>,
    pub presence: Presence,
}

impl Default for Config {
    fn default() -> Self {
        parse(DEFAULT_CONFIG, None).expect("config.default.toml має бути валідним")
    }
}

/// Розбирає конфіг користувача, доповнюючи відсутнє з `defaults`.
fn parse(text: &str, defaults: Option<&Config>) -> Result<Config> {
    let raw: RawConfig = toml::from_str(text)?;
    let Some(d) = defaults else {
        return Ok(Config {
            client_id: raw.client_id.context("client_id")?,
            assets_url: raw.assets_url.context("assets_url")?,
            log_path: raw.log_path,
            character: raw.character,
            presence: raw.presence,
        });
    };
    let p = raw.presence;
    let dp = &d.presence;
    // Кожна секція користувача — поверх відповідної секції за замовчуванням.
    let presence = Presence {
        default: p.default.over(&dp.default),
        campaign: p.campaign.over(&dp.campaign),
        map: p.map.over(&dp.map),
        town: p.town.over(&dp.town),
        hideout: p.hideout.over(&dp.hideout),
        other: p.other.over(&dp.other),
        atlas: p.atlas.over(&dp.atlas),
        panel: p.panel.over(&dp.panel),
        menu: p.menu.over(&dp.menu),
        afk: p.afk.over(&dp.afk),
    };
    Ok(Config {
        client_id: raw.client_id.unwrap_or_else(|| d.client_id.clone()),
        assets_url: raw.assets_url.unwrap_or_else(|| d.assets_url.clone()),
        log_path: raw.log_path,
        character: raw.character.filter(|c| !c.trim().is_empty()),
        presence,
    })
}

pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("poe-rpc").join("config.toml"))
}

pub fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("poe-rpc"))
}

/// Читає конфіг; якщо його нема — створює з документованим дефолтом.
pub fn load() -> Result<Config> {
    let defaults = Config::default();
    let Some(path) = config_path() else { return Ok(defaults) };
    if !path.exists() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        std::fs::write(&path, DEFAULT_CONFIG).ok();
        return Ok(defaults);
    }
    let text = std::fs::read_to_string(&path).with_context(|| format!("читання {}", path.display()))?;
    parse(&text, Some(&defaults)).with_context(|| format!("помилка в {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_parses() {
        let c = Config::default();
        assert!(c.presence.default.details.is_some());
        assert!(c.presence.campaign.details.is_some());
    }

    #[test]
    fn user_overrides_merge() {
        let d = Config::default();
        let c = parse("[presence.map]\nstate = \"x\"\n", Some(&d)).unwrap();
        assert_eq!(c.presence.map.state.as_deref(), Some("x"));
        assert_eq!(c.presence.map.details, d.presence.map.details);
        assert_eq!(c.client_id, d.client_id);
        assert!(parse("[presence.mapp]\n", Some(&d)).is_err());
    }
}
