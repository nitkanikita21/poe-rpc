//! Інкрементальне читання `Client.txt`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::parse::{Stamped, parse_line};

/// Скільки хвоста лога перечитувати при старті, щоб відновити стан
/// (останній рівень персонажа, поточна зона). Лог PoE може важити гігабайти.
const REPLAY_BYTES: u64 = 24 * 1024 * 1024;

pub struct Tailer {
    path: PathBuf,
    pos: u64,
    partial: Vec<u8>,
}

impl Tailer {
    /// Відкриває лог і повертає події з його хвоста для відновлення стану.
    pub fn open(path: &Path) -> std::io::Result<(Self, Vec<Stamped>)> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let start = len.saturating_sub(REPLAY_BYTES);
        file.seek(SeekFrom::Start(start))?;
        let mut buf = Vec::with_capacity((len - start) as usize);
        file.read_to_end(&mut buf)?;
        let mut t = Self { path: path.to_path_buf(), pos: start + buf.len() as u64, partial: Vec::new() };
        // Якщо почали з середини файлу — перший рядок неповний.
        let body = if start > 0 {
            buf.iter().position(|&b| b == b'\n').map_or(&buf[..0], |i| &buf[i + 1..])
        } else {
            &buf[..]
        };
        let events = t.feed(body);
        Ok((t, events))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Дочитує все нове, що з'явилось з минулого разу.
    pub fn poll(&mut self) -> Vec<Stamped> {
        let Ok(mut file) = File::open(&self.path) else { return Vec::new() };
        let Ok(len) = file.metadata().map(|m| m.len()) else { return Vec::new() };
        if len < self.pos {
            // Файл обрізали або перестворили — читаємо з початку.
            self.pos = 0;
            self.partial.clear();
        }
        if len == self.pos {
            return Vec::new();
        }
        if file.seek(SeekFrom::Start(self.pos)).is_err() {
            return Vec::new();
        }
        let mut buf = Vec::with_capacity((len - self.pos) as usize);
        if file.take(len - self.pos).read_to_end(&mut buf).is_err() {
            return Vec::new();
        }
        self.pos += buf.len() as u64;
        self.feed(&buf)
    }

    fn feed(&mut self, data: &[u8]) -> Vec<Stamped> {
        let mut out = Vec::new();
        let mut rest = data;
        while let Some(i) = rest.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = if self.partial.is_empty() {
                rest[..i].to_vec()
            } else {
                let mut l = std::mem::take(&mut self.partial);
                l.extend_from_slice(&rest[..i]);
                l
            };
            if let Some(ev) = parse_line(&String::from_utf8_lossy(&line_bytes)) {
                out.push(ev);
            }
            rest = &rest[i + 1..];
        }
        self.partial.extend_from_slice(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_appended_and_partial_lines() {
        let dir = std::env::temp_dir().join(format!("poe-rpc-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("Client.txt");
        std::fs::write(&p, "2026/12/18 15:37:35 ***** LOG FILE OPENING *****\n").unwrap();
        let (mut t, ev) = Tailer::open(&p).unwrap();
        assert_eq!(ev.len(), 1);

        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        write!(f, "2026/12/18 19:53:15 1 2caa05ff [DEBUG Client 316] Generating level 65 area \"Hide").unwrap();
        f.flush().unwrap();
        assert!(t.poll().is_empty());
        writeln!(f, "outShoreline\" with seed 1").unwrap();
        f.flush().unwrap();
        assert_eq!(t.poll().len(), 1);

        // Перестворення файлу.
        std::fs::write(&p, "2026/12/18 20:00:00 ***** LOG FILE OPENING *****\n").unwrap();
        assert_eq!(t.poll().len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
