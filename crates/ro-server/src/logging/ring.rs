//! The in-memory ring of the last formatted log lines (K95, R-LOG-5), served by the admin API as
//! `GET /logs/tail`. The admin API reads it without re-reading the rotating file.
//!
//! Lock order: the ring has one std `Mutex`, held only to push or copy lines, never across an
//! `await` or a call out.

use std::collections::VecDeque;
use std::io;
use std::num::NonZeroUsize;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Largest accepted `log.ring_lines`; bounds the memory the ring can take.
pub const MAX_RING_LINES: usize = 100_000;

/// A fixed-capacity buffer of log lines; the oldest line is dropped when it is full.
///
/// It is also the writer of the ring's `tracing` layer: each formatted event arrives as one
/// `write` call (the fmt layer formats into a buffer first) and becomes one line, without its
/// trailing newline.
#[derive(Debug)]
pub struct LogRing {
    capacity: NonZeroUsize,
    lines: Mutex<VecDeque<String>>,
}

impl LogRing {
    /// An empty ring that keeps at most `capacity` lines.
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            capacity,
            lines: Mutex::new(VecDeque::new()),
        }
    }

    /// Most lines kept.
    pub fn capacity(&self) -> usize {
        self.capacity.get()
    }

    /// Lines kept now.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// Whether no line is kept.
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Appends a line, dropping the oldest one when the ring is full.
    pub fn push(&self, line: &str) {
        // The copy is made before the lock: other threads wait for the ring only as long as the push.
        let line = line.to_owned();
        let mut lines = self.lock();
        if lines.len() >= self.capacity.get() {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    /// The last `n` lines, oldest first; all lines when fewer are kept.
    pub fn tail(&self, n: usize) -> Vec<String> {
        let lines = self.lock();
        let skip = lines.len().saturating_sub(n);
        lines.iter().skip(skip).cloned().collect()
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<String>> {
        // A panic while holding the lock cannot leave a half-written line: the guard protects
        // whole push/pop calls only, so the data stays usable.
        self.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl io::Write for &LogRing {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        self.push(text.trim_end_matches(['\r', '\n']));
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl ro_admin::LogTail for LogRing {
    fn tail(&self, n: usize) -> Vec<String> {
        LogRing::tail(self, n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn ring(capacity: usize) -> LogRing {
        LogRing::new(NonZeroUsize::new(capacity).unwrap())
    }

    #[test]
    fn keeps_the_last_capacity_lines_oldest_first() {
        let r = ring(3);
        for i in 1..=5 {
            r.push(&format!("line {i}"));
        }
        assert_eq!(r.capacity(), 3);
        assert_eq!(r.len(), 3);
        assert_eq!(r.tail(10), ["line 3", "line 4", "line 5"]);
    }

    #[test]
    fn tail_returns_the_newest_n_lines() {
        let r = ring(10);
        for i in 1..=6 {
            r.push(&format!("{i}"));
        }
        assert_eq!(r.tail(2), ["5", "6"]);
        assert_eq!(r.tail(6), ["1", "2", "3", "4", "5", "6"]);
        assert!(r.tail(0).is_empty());
    }

    #[test]
    fn empty_ring_has_no_tail() {
        let r = ring(4);
        assert!(r.is_empty());
        assert!(r.tail(100).is_empty());
    }

    #[test]
    fn a_write_becomes_one_line_without_its_newline() {
        let r = ring(4);
        (&r).write_all(b"[t] [info] [main] boot: a\r\n").unwrap();
        (&r).write_all("[t] [info] [main] boot: \u{e7}\n".as_bytes())
            .unwrap();
        assert_eq!(
            r.tail(4),
            [
                "[t] [info] [main] boot: a",
                "[t] [info] [main] boot: \u{e7}"
            ]
        );
    }

    #[test]
    fn serves_the_admin_log_tail_trait() {
        let r = ring(2);
        r.push("a");
        r.push("b");
        r.push("c");
        let tail: &dyn ro_admin::LogTail = &r;
        assert_eq!(tail.tail(5), ["b", "c"]);
    }
}
