//! A profile's run log (maa-webui DESIGN 9 and section 8's `/api/log`): every line goes to a ring in memory with a
//! sequence number, to `logs/YYYY-MM-DD.log` and to the event stream. Unlike maa-webui the files have limits (SPEC 4.2):
//! kept 3 days (today and the two before) and at most 128 MB per profile in all, the oldest days removed first; when
//! today's file alone reaches the limit it stops with one line saying so, while the page's live log goes on.

use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

pub const RING_SIZE: usize = 5000;
pub const KEEP_DAYS: i64 = 3;
pub const MAX_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }
}

struct DayFile {
    date: String,
    file: File,
    /// Bytes in today's file.
    size: u64,
    /// Bytes in the older days' files.
    older: u64,
    full: bool,
}

pub struct RunLog {
    folder: PathBuf,
    ring: VecDeque<Value>,
    ring_size: usize,
    last_seq: u64,
    day: Option<DayFile>,
    max_bytes: u64,
}

impl RunLog {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self::with_limits(folder, RING_SIZE, MAX_BYTES)
    }

    pub fn with_limits(folder: impl Into<PathBuf>, ring_size: usize, max_bytes: u64) -> Self {
        Self { folder: folder.into(), ring: VecDeque::new(), ring_size, last_seq: 0, day: None, max_bytes }
    }

    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    /// The lines after `after`, oldest first.
    pub fn after(&self, after: u64) -> Vec<Value> {
        self.ring.iter().filter(|line| line["seq"].as_u64().unwrap_or(0) > after).cloned().collect()
    }

    pub fn clear(&mut self) {
        self.ring.clear();
    }

    /// Adds a line (time now) and returns it as the API shows it.
    pub fn push(&mut self, level: Level, text: &str) -> Value {
        let now = jiff::ZonedDateTime::now();
        let stamp = now.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string();
        self.last_seq += 1;
        let line = json!({"seq": self.last_seq, "ts": stamp, "level": level.name(), "text": text});
        self.ring.push_back(line.clone());
        while self.ring.len() > self.ring_size {
            self.ring.pop_front();
        }
        let date = now.strftime("%Y-%m-%d").to_string();
        self.write(&date, &format!("{stamp} {:<5} {text}\n", level.name().to_uppercase()));
        line
    }

    fn write(&mut self, date: &str, text: &str) {
        if self.day.as_ref().is_none_or(|day| day.date != date) {
            self.day = self.open(date);
        }
        let max = self.max_bytes;
        let Some(day) = self.day.as_mut() else {
            return;
        };
        if day.full {
            return;
        }
        let bytes = text.len() as u64;
        if day.size + bytes > max {
            let note = format!("{} WARN  the log of this day reached {} MB; further lines are not written to this file\n", text.split(' ').next().unwrap_or_default(), max / 1024 / 1024);
            let _ = day.file.write_all(note.as_bytes());
            day.full = true;
            return;
        }
        if day.file.write_all(text.as_bytes()).is_ok() {
            day.size += bytes;
        }
        if day.size + day.older > max {
            let folder = self.folder.clone();
            day.older = prune(&folder, date, max.saturating_sub(day.size));
        }
    }

    fn open(&self, date: &str) -> Option<DayFile> {
        fs::create_dir_all(&self.folder).ok()?;
        let path = self.folder.join(format!("{date}.log"));
        let file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
        let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
        let older = prune(&self.folder, date, self.max_bytes.saturating_sub(size));
        Some(DayFile { date: date.to_owned(), file, size, older, full: size >= self.max_bytes })
    }
}

/// Removes the day files older than the last `KEEP_DAYS` days, then the oldest others but `today` while they take more
/// than `room` bytes in all. Returns the bytes of the files left besides today's.
fn prune(folder: &Path, today: &str, room: u64) -> u64 {
    let oldest_kept = jiff::civil::Date::strptime("%Y-%m-%d", today).ok().and_then(|date| date.checked_sub(jiff::Span::new().days(KEEP_DAYS - 1)).ok()).map(|date| date.to_string());
    let mut days: Vec<(String, PathBuf, u64)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let date = name.strip_suffix(".log")?.to_owned();
            (date.len() == 10 && date.as_bytes()[4] == b'-' && date != today).then(|| (date, entry.path(), entry.metadata().map(|meta| meta.len()).unwrap_or(0)))
        })
        .collect();
    days.sort();
    let mut kept = Vec::new();
    for (date, path, size) in days {
        if oldest_kept.as_ref().is_some_and(|oldest| date < *oldest) {
            let _ = fs::remove_file(&path);
        } else {
            kept.push((path, size));
        }
    }
    let mut total: u64 = kept.iter().map(|(_, size)| size).sum();
    for (path, size) in kept {
        if total <= room {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> String {
        jiff::ZonedDateTime::now().strftime("%Y-%m-%d").to_string()
    }

    fn day_before(days: i64) -> String {
        let date = jiff::civil::Date::strptime("%Y-%m-%d", today()).unwrap();
        date.checked_sub(jiff::Span::new().days(days)).unwrap().to_string()
    }

    #[test]
    fn lines_have_sequence_numbers_and_a_ring() {
        let folder = tempfile::tempdir().unwrap();
        let mut log = RunLog::with_limits(folder.path(), 3, MAX_BYTES);
        for text in ["a", "b", "c", "d"] {
            log.push(Level::Info, text);
        }
        assert_eq!(log.last_seq(), 4);
        let texts: Vec<Value> = log.after(0).iter().map(|line| line["text"].clone()).collect();
        assert_eq!(texts, ["b", "c", "d"]);
        assert_eq!(log.after(3).len(), 1);
        let written = fs::read_to_string(folder.path().join(format!("{}.log", today()))).unwrap();
        assert!(written.lines().nth(1).unwrap().ends_with(" INFO  b"), "{written}");
    }

    #[test]
    fn old_days_go_after_three_days() {
        let folder = tempfile::tempdir().unwrap();
        for days in [1, 2, 3, 9] {
            fs::write(folder.path().join(format!("{}.log", day_before(days))), "x\n").unwrap();
        }
        fs::write(folder.path().join("notes.txt"), "kept").unwrap();
        let mut log = RunLog::new(folder.path());
        log.push(Level::Warn, "first");
        let mut names: Vec<String> = fs::read_dir(folder.path()).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let mut expected = vec![format!("{}.log", day_before(2)), format!("{}.log", day_before(1)), format!("{}.log", today()), "notes.txt".to_owned()];
        expected.sort();
        assert_eq!(names, expected);
    }

    #[test]
    fn the_size_limit_removes_older_days_then_stops_today() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(format!("{}.log", day_before(2))), vec![b'x'; 400]).unwrap();
        fs::write(folder.path().join(format!("{}.log", day_before(1))), vec![b'x'; 400]).unwrap();
        let mut log = RunLog::with_limits(folder.path(), 10, 1000);
        for _ in 0..4 {
            log.push(Level::Info, &"y".repeat(60));
        }
        assert!(!folder.path().join(format!("{}.log", day_before(2))).exists(), "the oldest day goes first");
        assert!(folder.path().join(format!("{}.log", day_before(1))).exists());
        for _ in 0..20 {
            log.push(Level::Info, &"y".repeat(60));
        }
        let written = fs::read_to_string(folder.path().join(format!("{}.log", today()))).unwrap();
        assert!(written.len() <= 1000 + 200, "{}", written.len());
        assert!(written.trim_end().ends_with("further lines are not written to this file"), "{written}");
        assert!(!folder.path().join(format!("{}.log", day_before(1))).exists());
        assert_eq!(log.after(0).len(), 10, "the live log goes on");
    }
}
