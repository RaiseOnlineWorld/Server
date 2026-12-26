//! The memory of this process as the system counts it, and the heap blocks when the feature `heap`
//! counts them.

/// The resident memory of this process in bytes; `None` where the system does not tell it in a form
/// read here. No crate and no unsafe call is worth one number.
#[cfg(target_os = "linux")]
pub fn resident_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    kilobytes(line)
}

/// The resident memory of this process in bytes; `None` when `tasklist` does not answer.
#[cfg(windows)]
pub fn resident_bytes() -> Option<u64> {
    let filter = format!("PID eq {}", std::process::id());
    let output = std::process::Command::new("tasklist")
        .args(["/FI", &filter, "/FO", "CSV", "/NH"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    // The last column, in thousands separated as the user's language does.
    kilobytes(text.trim().rsplit("\",\"").next()?)
}

/// The resident memory of this process; not read on this system.
#[cfg(not(any(target_os = "linux", windows)))]
pub fn resident_bytes() -> Option<u64> {
    None
}

/// The digits of `text`, a number of KiB, as bytes.
#[cfg_attr(
    not(any(target_os = "linux", windows)),
    allow(dead_code, reason = "the systems above use it")
)]
fn kilobytes(text: &str) -> Option<u64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse::<u64>().ok()?.checked_mul(1024)
}

/// Heap blocks allocated since the program began. Only while a `dhat` profiler runs, which the
/// program starts.
#[cfg(feature = "heap")]
pub fn heap_blocks() -> Option<u64> {
    Some(dhat::HeapStats::get().total_blocks)
}

/// Heap blocks are counted with the feature `heap` only.
#[cfg(not(feature = "heap"))]
pub fn heap_blocks() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_of_kilobytes_is_read_with_any_separator() {
        assert_eq!(kilobytes("   10240 kB"), Some(10_485_760));
        assert_eq!(kilobytes("12.345 K\""), Some(12_641_280));
        assert_eq!(kilobytes("12,345 K\""), Some(12_641_280));
        assert_eq!(kilobytes("none"), None);
    }
}
