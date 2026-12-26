//! One file per local day: `<prefix>.<YYYY-MM-DD>`, a new one with the first write after midnight.
//!
//! `tracing_appender` rolls at midnight UTC, so for a reader of local time stamps the wire log went on
//! in the file of the day before (gap G-K36-14). This one takes the day from the clock that stamps the
//! lines.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::format::LineEnv;

/// Year, month and day.
type Day = (i16, i8, i8);

/// A daily file (module documentation).
#[derive(Debug)]
pub struct DailyFile<E> {
    dir: PathBuf,
    prefix: &'static str,
    /// Files kept, the running one included; 0 keeps every file.
    keep: usize,
    env: E,
    day: Day,
    file: File,
}

impl<E: LineEnv> DailyFile<E> {
    /// Opens today's file in `dir`, appending to it, and deletes the oldest beyond `keep`.
    ///
    /// # Errors
    /// The file cannot be opened.
    pub fn open(dir: &Path, prefix: &'static str, keep: usize, env: E) -> io::Result<Self> {
        let day = today(&env);
        let file = open_day(dir, prefix, day)?;
        let daily = Self {
            dir: dir.to_owned(),
            prefix,
            keep,
            env,
            day,
            file,
        };
        daily.delete_oldest();
        Ok(daily)
    }

    /// Deletes the oldest files beyond `keep`. A file that cannot be deleted stays; the next day
    /// tries again.
    fn delete_oldest(&self) {
        if self.keep == 0 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| self.is_ours(path))
            .collect();
        // The dates sort as text.
        files.sort();
        let surplus = files.len().saturating_sub(self.keep);
        for file in files.iter().take(surplus) {
            let _ = std::fs::remove_file(file);
        }
    }

    /// Whether `path` is `<prefix>.<YYYY-MM-DD>`.
    fn is_ours(&self, path: &Path) -> bool {
        path.file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(self.prefix)?.strip_prefix('.'))
            .is_some_and(|date| {
                date.len() == 10 && date.bytes().all(|b| b.is_ascii_digit() || b == b'-')
            })
    }
}

fn today<E: LineEnv>(env: &E) -> Day {
    let now = env.now();
    (now.year(), now.month(), now.day())
}

fn open_day(dir: &Path, prefix: &str, (year, month, day): Day) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("{prefix}.{year:04}-{month:02}-{day:02}")))
}

impl<E: LineEnv> Write for DailyFile<E> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let day = today(&self.env);
        if day != self.day {
            self.file = open_day(&self.dir, self.prefix, day)?;
            self.day = day;
            self.delete_oldest();
        }
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
