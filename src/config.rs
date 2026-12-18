use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub const DEFAULT_CLIENT_ID: &str = "1328876348361412619"; // «Path of Exile 2» у Discord
pub const DEFAULT_ASSETS_URL: &str = "https://raw.githubusercontent.com/nitkanikita21/poe-rpc/main/assets";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Uk,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZoneNames {
    /// Як у грі (мова клієнта).
    Game,
    /// Англійська назва з вікі, якщо відома.
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Timer {
    /// Скільки часу в поточній зоні.
    Zone,
    /// Скільки часу з запуску гри.
    Session,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Discord Application ID. За замовчуванням — офіційний «Path of Exile 2».
    pub client_id: String,
    /// Звідки Discord бере картинки: `<assets_url>/zones/<key>.jpg`, `<assets_url>/classes/<key>.png`.
    pub assets_url: String,
    /// Шлях до `Client.txt`; порожньо — шукати автоматично.
    pub log_path: Option<PathBuf>,
    pub lang: Lang,
    pub zone_names: ZoneNames,
    pub timer: Timer,
    /// Кнопка «Зона на вікі» у статусі.
    pub wiki_button: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            client_id: DEFAULT_CLIENT_ID.into(),
            assets_url: DEFAULT_ASSETS_URL.into(),
            log_path: None,
            lang: Lang::Uk,
            zone_names: ZoneNames::Game,
            timer: Timer::Zone,
            wiki_button: true,
        }
    }
}

pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("poe-rpc").join("config.toml"))
}

pub fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("poe-rpc"))
}

/// Читає конфіг; якщо його нема — створює з налаштуваннями за замовчуванням.
pub fn load() -> Result<Config> {
    let Some(path) = config_path() else { return Ok(Config::default()) };
    if !path.exists() {
        let cfg = Config::default();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        let text = format!(
            "# poe-rpc — Discord Rich Presence для Path of Exile 2\n\
             # log_path = \"/шлях/до/Path of Exile 2/logs/Client.txt\"  # якщо автопошук не знайшов\n\
             # lang: uk | en;  zone_names: game | english;  timer: zone | session\n\n{}",
            toml::to_string_pretty(&cfg)?
        );
        std::fs::write(&path, text).ok();
        return Ok(cfg);
    }
    let text = std::fs::read_to_string(&path).with_context(|| format!("читання {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("розбір {}", path.display()))
}
