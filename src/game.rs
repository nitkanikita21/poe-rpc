//! Game detection: whether it is running and where its `Client.txt` is.

use std::path::{Path, PathBuf};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const LOG_REL: &str = "logs/Client.txt";

/// Tracks the PoE2 process. The check is cheap: only names and command lines.
pub struct ProcessWatch {
    sys: System,
}

impl ProcessWatch {
    pub fn new() -> Option<Self> {
        System::new().ok().map(|sys| Self { sys })
    }

    /// Returns the game directory (if it could be determined), `Some(None)` if the
    /// game is running but its directory is unknown, `None` if it is not running.
    pub fn find(&mut self) -> Option<Option<PathBuf>> {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet).with_exe(UpdateKind::OnlyIfNotSet).without_tasks(),
        );
        let mut found = None;
        for p in self.sys.processes().values() {
            let name = p.name().to_string_lossy().to_lowercase();
            let cmd: String = p.cmd().iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join(" ");
            let haystack = format!("{name} {}", cmd.to_lowercase());
            if !haystack.contains("pathofexile") {
                continue;
            }
            // Filter out PoE1: require "Path of Exile 2" in the path, if a path is visible.
            let has_path = cmd.contains('/') || cmd.contains('\\');
            if has_path && !haystack.contains("path of exile 2") && !haystack.contains("poe2") {
                continue;
            }
            let dir = game_dir_from_cmd(&cmd);
            if dir.is_some() {
                return Some(dir);
            }
            found = Some(None);
        }
        found
    }
}

/// Extracts the game directory from a command line: `/mnt/.../Path of Exile 2/PathOfExileSteam.exe`,
/// `Z:\mnt\...\Path of Exile 2\PathOfExileSteam.exe` (Wine) and `C:\...` (Windows).
fn game_dir_from_cmd(cmd: &str) -> Option<PathBuf> {
    let lower = cmd.to_lowercase();
    let end = lower.find("path of exile 2")? + "path of exile 2".len();
    let raw = cmd[find_path_start(&cmd[..end])..end].trim_start_matches('"');
    let path = if cfg!(windows) {
        PathBuf::from(raw)
    } else if let Some(rest) = raw.strip_prefix("Z:\\").or_else(|| raw.strip_prefix("z:\\")) {
        PathBuf::from(format!("/{}", rest.replace('\\', "/")))
    } else {
        PathBuf::from(raw.replace('\\', "/"))
    };
    path.join(LOG_REL).exists().then_some(path)
}

/// Start of the path: the first `/` or `X:\` before the end.
fn find_path_start(s: &str) -> usize {
    let unix = s.rfind(" /").map(|i| i + 1).or_else(|| s.starts_with('/').then_some(0));
    let win = s
        .char_indices()
        .rev()
        .find(|&(i, c)| c == ':' && s[i + 1..].starts_with('\\') && i > 0)
        .map(|(i, _)| i - 1);
    match (unix, win) {
        (Some(a), Some(b)) => a.max(b),
        (a, b) => a.or(b).unwrap_or(0),
    }
}

/// `Client.txt` candidates without a running game: Steam libraries + default paths.
pub fn candidate_logs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for lib in steam_libraries() {
        dirs.push(lib.join("steamapps/common/Path of Exile 2"));
    }
    if cfg!(windows) {
        for base in ["C:\\Program Files (x86)", "C:\\Program Files"] {
            dirs.push(Path::new(base).join("Grinding Gear Games\\Path of Exile 2"));
            dirs.push(Path::new(base).join("Steam\\steamapps\\common\\Path of Exile 2"));
        }
    }
    let mut logs: Vec<PathBuf> = dirs.into_iter().map(|d| d.join(LOG_REL)).filter(|p| p.exists()).collect();
    // Most recently modified log first.
    logs.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
    logs.dedup();
    logs
}

fn steam_libraries() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join(".local/share/Steam"));
        roots.push(home.join(".steam/steam"));
        roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
    }
    if cfg!(windows) {
        roots.push(PathBuf::from("C:\\Program Files (x86)\\Steam"));
    }
    let mut libs = Vec::new();
    for root in roots {
        let vdf = root.join("steamapps/libraryfolders.vdf");
        let Ok(text) = std::fs::read_to_string(&vdf) else { continue };
        libs.push(root.clone());
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("\"path\"") {
                let p = rest.trim().trim_matches('"').replace("\\\\", "\\");
                libs.push(PathBuf::from(p));
            }
        }
    }
    libs.sort();
    libs.dedup();
    libs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_start() {
        let s = r"C:\windows\system32\steam.exe Z:\mnt\ssd games\Path of Exile 2";
        assert_eq!(&s[find_path_start(s)..], r"Z:\mnt\ssd games\Path of Exile 2");
        let u = "proton waitforexitandrun /mnt/ssd_games/x/Path of Exile 2";
        assert_eq!(&u[find_path_start(u)..], "/mnt/ssd_games/x/Path of Exile 2");
    }
}
