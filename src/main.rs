//! poe-rpc — Discord Rich Presence for Path of Exile 2.
//!
//! Reads the game's `Client.txt` (area, level, class, deaths, party, AFK) and shows
//! it as a Discord status with area art and ascendancy portraits.

mod config;
mod data;
mod discord;
mod game;
mod parse;
mod presence;
mod state;
mod tail;
mod template;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::Result;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use discord::{Discord, Outcome};
use state::{Character, State};
use tail::Tailer;

/// Fallback log polling in case inotify misses something.
const POLL_EVERY: Duration = Duration::from_secs(2);
const PROC_EVERY: Duration = Duration::from_secs(3);

enum Msg {
    LogTouched,
    ConfigTouched,
    /// `None` — game not running; `Some(dir)` — running (game dir, if known).
    Game(Option<Option<PathBuf>>),
    Quit,
}

fn main() -> Result<()> {
    let mut cfg = config::load()?;
    let (tx, rx) = mpsc::channel::<Msg>();
    let _config_watch = config::config_path().and_then(|p| {
        eprintln!("[poe-rpc] config: {}", p.display());
        watch_file(&p, tx.clone(), || Msg::ConfigTouched)
    });
    {
        let tx = tx.clone();
        ctrlc::set_handler(move || {
            let _ = tx.send(Msg::Quit);
        })?;
    }
    let force = std::env::args().any(|a| a == "--force");
    if force {
        // For testing without the game: pretend it is running.
        let _ = tx.send(Msg::Game(Some(None)));
    } else {
        spawn_process_watch(tx.clone());
    }

    let mut state = State::default();
    state.set_pinned(cfg.character.clone());
    if let Some(c) = load_character() {
        state.remember(c);
    }
    let mut log: Option<(Tailer, RecommendedWatcher)> = None;
    let mut game_dir: Option<PathBuf> = None;

    let initial_log = cfg.log_path.clone().or_else(|| game::candidate_logs().into_iter().next());
    if let Some(p) = initial_log {
        log = open_log(&p, &mut state, &tx);
    } else {
        eprintln!("[poe-rpc] Client.txt not found yet — waiting for the game to start");
    }

    let mut discord = Discord::new(cfg.client_id.clone());
    let mut retry_at: Option<Instant> = None;
    let mut last_shown = String::new();
    let mut saved_me = None; // the first pass always refreshes the cache

    loop {
        let wait = retry_at.map_or(POLL_EVERY, |t| t.saturating_duration_since(Instant::now()).min(POLL_EVERY));
        match rx.recv_timeout(wait) {
            Ok(Msg::Quit) => break,
            Ok(Msg::Game(g)) => {
                let running = g.is_some();
                if running != state.game_running {
                    eprintln!("[poe-rpc] game {}", if running { "started" } else { "closed" });
                }
                state.game_running = running;
                if let Some(Some(dir)) = g
                    && cfg.log_path.is_none()
                    && game_dir.as_ref() != Some(&dir)
                {
                    let p = dir.join("logs").join("Client.txt");
                    if log.as_ref().is_none_or(|(t, _)| t.path() != p) {
                        log = open_log(&p, &mut state, &tx);
                    }
                    game_dir = Some(dir);
                }
                if running && log.is_none() {
                    // Game is running but its dir is unknown — retry auto-detection.
                    if let Some(p) = game::candidate_logs().into_iter().next() {
                        log = open_log(&p, &mut state, &tx);
                    }
                }
            }
            Ok(Msg::ConfigTouched) => match config::load() {
                Ok(new) => {
                    if new.client_id != cfg.client_id {
                        discord.disconnect();
                        discord = Discord::new(new.client_id.clone());
                    }
                    cfg = new;
                    state.set_pinned(cfg.character.clone());
                    eprintln!("[poe-rpc] config reloaded");
                }
                Err(e) => eprintln!("[poe-rpc] {e:#} — keeping the previous config"),
            },
            Ok(Msg::LogTouched) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if let Some((tailer, _)) = &mut log {
            for ev in tailer.poll() {
                state.apply(&ev);
            }
        }
        if state.me != saved_me {
            save_character(state.me.as_ref());
            saved_me = state.me.clone();
        }

        let activity = presence::build(&state, &cfg);
        match discord.show(activity.as_ref()) {
            Outcome::Done => {
                retry_at = None;
                let shown = describe(activity.as_ref());
                if shown != last_shown {
                    if !shown.is_empty() {
                        eprintln!("[status] {shown}");
                    }
                    last_shown = shown;
                }
            }
            Outcome::RetryAt(t) => retry_at = Some(t),
        }
    }

    discord.disconnect();
    Ok(())
}

fn open_log(path: &Path, state: &mut State, tx: &mpsc::Sender<Msg>) -> Option<(Tailer, RecommendedWatcher)> {
    let (tailer, replay) = match Tailer::open(path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[poe-rpc] cannot open {}: {e}", path.display());
            return None;
        }
    };
    let running = state.game_running;
    for ev in &replay {
        state.apply(ev);
    }
    state.game_running = running;
    eprintln!("[poe-rpc] log: {} (replayed {} events)", path.display(), replay.len());

    let watcher = watch_file(path, tx.clone(), || Msg::LogTouched)?;
    Some((tailer, watcher))
}

/// Watches a file via inotify (through its directory, since the file may be recreated).
fn watch_file(path: &Path, tx: mpsc::Sender<Msg>, msg: fn() -> Msg) -> Option<RecommendedWatcher> {
    let file_name = path.file_name().map(|n| n.to_owned());
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res
            && !ev.kind.is_access()
            && ev.paths.iter().any(|p| p.file_name() == file_name.as_deref())
        {
            let _ = tx.send(msg());
        }
    })
    .ok()?;
    let dir = path.parent().unwrap_or(Path::new("."));
    if let Err(e) = watcher.watch(dir, RecursiveMode::NonRecursive) {
        eprintln!("[poe-rpc] inotify unavailable for {} ({e})", dir.display());
    }
    Some(watcher)
}

fn spawn_process_watch(tx: mpsc::Sender<Msg>) {
    std::thread::spawn(move || {
        let Some(mut watch) = game::ProcessWatch::new() else {
            eprintln!("[poe-rpc] cannot read the process list — assuming the game is running");
            let _ = tx.send(Msg::Game(Some(None)));
            return;
        };
        let mut last: Option<Option<Option<PathBuf>>> = None;
        loop {
            let now = watch.find();
            if last.as_ref() != Some(&now) {
                if tx.send(Msg::Game(now.clone())).is_err() {
                    return;
                }
                last = Some(now);
            }
            std::thread::sleep(PROC_EVERY);
        }
    });
}

fn describe(a: Option<&discord_rich_presence::activity::Activity<'static>>) -> String {
    let Some(a) = a else { return String::new() };
    let v = serde_json::to_value(a).unwrap_or_default();
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let party = v.pointer("/party/size").map(|p| format!(" {p}")).unwrap_or_default();
    format!("{} | {}{party}", s("details"), s("state"))
}

fn character_cache() -> Option<PathBuf> {
    config::cache_dir().map(|d| d.join("character.json"))
}

fn load_character() -> Option<Character> {
    let text = std::fs::read_to_string(character_cache()?).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_character(c: Option<&Character>) {
    let (Some(path), Some(c)) = (character_cache(), c) else { return };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    if let Ok(json) = serde_json::to_string(c) {
        std::fs::write(path, json).ok();
    }
}
