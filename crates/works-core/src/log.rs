//! The app's log: one text file that is set aside when it grows too
//! large, with a few older parts kept beside it.
//!
//! Every line passes through [`clean`] on its way in, whatever wrote it.
//! That is the last guard against two things: an API key reaching the
//! disk because some error message carried it, and text from a file or a
//! reply forging extra log lines.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::{Error, Timestamp};

const FILE_NAME: &str = "works-read.log";
/// The longest line kept; the rest of a longer one is dropped.
const MAX_LINE_BYTES: usize = 2000;
/// What a key is replaced with.
const HIDDEN: &str = "[hidden]";
/// How long a run of key characters after `sk-` must be before it is
/// taken for a key. Real keys are far longer; ordinary words are not.
const MIN_KEY_TAIL: usize = 16;

/// How serious a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
    Error,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// How large the log may grow and how many older parts are kept.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_bytes: u64,
    pub older_parts: u32,
}

impl Limits {
    /// One megabyte in use and three set aside: months of an app that
    /// logs little, and never more than four megabytes on disk.
    pub const DEFAULT: Self = Self {
        max_bytes: 1024 * 1024,
        older_parts: 3,
    };
}

/// The open log.
#[derive(Debug)]
pub struct Log {
    dir: PathBuf,
    limits: Limits,
    file: File,
    written: u64,
}

impl Log {
    /// Opens the log in `dir`, making the folder if it is missing. The
    /// folder and the files are closed to every account but the owner's.
    pub fn open(dir: &Path, limits: Limits) -> Result<Self, Error> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| Error::file("make the folder for its log", dir, e))?;
        let (file, written) = open_current(dir)?;
        Ok(Self {
            dir: dir.to_owned(),
            limits,
            file,
            written,
        })
    }

    /// Adds one line, stamped with `now`. The clock is handed in so that
    /// the core never reads it.
    pub fn write(&mut self, now: SystemTime, level: Level, message: &str) -> Result<(), Error> {
        let line = format!(
            "{} {} {}\n",
            Timestamp::from_system(now),
            level.label(),
            clean(message)
        );
        let length = line.len() as u64;
        if self.written > 0 && self.written.saturating_add(length) > self.limits.max_bytes {
            self.rotate()?;
        }
        self.file
            .write_all(line.as_bytes())
            .map_err(|e| Error::file("write to its log", &self.current(), e))?;
        self.written = self.written.saturating_add(length);
        Ok(())
    }

    fn current(&self) -> PathBuf {
        self.dir.join(FILE_NAME)
    }

    fn part(&self, n: u32) -> PathBuf {
        self.dir.join(format!("{FILE_NAME}.{n}"))
    }

    /// Sets the full log aside as part 1, moving each older part up one
    /// and dropping the oldest.
    fn rotate(&mut self) -> Result<(), Error> {
        let moving = |e| Error::file("set aside its full log", &self.dir, e);
        if self.limits.older_parts == 0 {
            std::fs::remove_file(self.current()).map_err(moving)?;
        } else {
            for n in (1..self.limits.older_parts).rev() {
                let from = self.part(n);
                if from.exists() {
                    std::fs::rename(from, self.part(n + 1)).map_err(moving)?;
                }
            }
            std::fs::rename(self.current(), self.part(1)).map_err(moving)?;
        }
        let (file, written) = open_current(&self.dir)?;
        self.file = file;
        self.written = written;
        Ok(())
    }
}

fn open_current(dir: &Path) -> Result<(File, u64), Error> {
    let path = dir.join(FILE_NAME);
    let opening = |e| Error::file("open its log", &path, e);
    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(&path)
        .map_err(opening)?;
    let written = file.metadata().map_err(opening)?.len();
    Ok((file, written))
}

/// `message` as it may be written: on one line, of bounded length, and
/// with anything shaped like an API key replaced.
pub fn clean(message: &str) -> String {
    let mut out = String::with_capacity(message.len().min(MAX_LINE_BYTES));
    let mut rest = message;
    while let Some(c) = rest.chars().next() {
        if out.len() >= MAX_LINE_BYTES {
            out.push('…');
            break;
        }
        if let Some(after) = key_at(rest) {
            out.push_str(HIDDEN);
            rest = after;
            continue;
        }
        // A line break or other control character in a title or an
        // error must not start what looks like a new log line.
        out.push(if c.is_control() { ' ' } else { c });
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// If `text` starts with something shaped like an API key, the text
/// after it. Keys start `sk-` and run on in letters, digits, hyphens,
/// and underscores.
fn key_at(text: &str) -> Option<&str> {
    let tail = text.strip_prefix("sk-")?;
    let end = tail
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(tail.len());
    (end >= MIN_KEY_TAIL).then(|| &tail[end..])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, UNIX_EPOCH};

    /// A new, empty folder for one test.
    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "works-core-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn writes_a_stamped_line() {
        let dir = temp_dir("log-line");
        let mut log = Log::open(&dir, Limits::DEFAULT).unwrap();
        // 30 December 2026, 14:05:09 UTC.
        log.write(at(1_798_639_509), Level::Info, "started")
            .unwrap();
        assert_eq!(read(&dir, FILE_NAME), "2026-12-30T14:05:09Z info started\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn log_and_folder_are_the_owners_alone() {
        let root = temp_dir("log-mode");
        let dir = root.join("logs");
        let mut log = Log::open(&dir, Limits::DEFAULT).unwrap();
        log.write(at(0), Level::Info, "x").unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join(FILE_NAME)), 0o600);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_key_never_reaches_the_file() {
        let dir = temp_dir("log-key");
        let mut log = Log::open(&dir, Limits::DEFAULT).unwrap();
        let key = "sk-ant-api03-TESTONLY-notarealkey-0000";
        for message in [
            format!("request failed: header x-api-key: {key}"),
            key.to_string(),
            format!("key=\"{key}\", retrying"),
            format!("two keys {key} and sk-or-v1-TESTONLY-notarealkey-1111."),
        ] {
            log.write(at(0), Level::Error, &message).unwrap();
        }
        let text = read(&dir, FILE_NAME);
        assert!(!text.contains("TESTONLY"), "{text}");
        assert!(!text.contains("sk-ant"), "{text}");
        assert_eq!(text.matches(HIDDEN).count(), 5);
        assert!(text.contains("\", retrying"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        for text in [
            "Imported 379 entries",
            "task-list sk-1 ask-me",
            "The Risk-Taker: A Novel",
            "sk-short-word",
        ] {
            assert_eq!(clean(text), text);
        }
    }

    #[test]
    fn a_message_cannot_forge_a_line() {
        let cleaned = clean("title\n2026-01-01T00:00:00Z error forged\r\x1b[31m");
        assert!(!cleaned.contains(['\n', '\r', '\x1b']));
        assert!(cleaned.starts_with("title 2026"));
    }

    #[test]
    fn a_long_message_is_cut() {
        let cleaned = clean(&"é".repeat(5000));
        assert!(cleaned.len() <= MAX_LINE_BYTES + 8);
        assert!(cleaned.ends_with('…'));
    }

    #[test]
    fn a_full_log_is_set_aside_and_the_oldest_part_dropped() {
        let dir = temp_dir("log-rotate");
        let limits = Limits {
            max_bytes: 100,
            older_parts: 2,
        };
        let mut log = Log::open(&dir, limits).unwrap();
        // Each line is 21 + 1 + 4 + 1 + 40 + 1 = 68 bytes, so every
        // write after the first sets the log aside.
        for n in 0..4 {
            log.write(at(0), Level::Info, &n.to_string().repeat(40))
                .unwrap();
        }
        assert!(read(&dir, FILE_NAME).contains(&"3".repeat(40)));
        assert!(read(&dir, &format!("{FILE_NAME}.1")).contains(&"2".repeat(40)));
        assert!(read(&dir, &format!("{FILE_NAME}.2")).contains(&"1".repeat(40)));
        assert!(!dir.join(format!("{FILE_NAME}.3")).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reopening_carries_on_in_the_same_file() {
        let dir = temp_dir("log-reopen");
        for word in ["first", "second"] {
            let mut log = Log::open(&dir, Limits::DEFAULT).unwrap();
            log.write(at(0), Level::Warning, word).unwrap();
        }
        let text = read(&dir, FILE_NAME);
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("warning second"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
