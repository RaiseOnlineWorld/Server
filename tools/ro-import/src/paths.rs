//! Paths inside a snapshot: relative, with `/` as separator.

/// Name of the manifest file of a snapshot.
pub const MANIFEST_FILE: &str = "manifest.toml";

/// Checks the form of a path within a snapshot. The error is the reason it is rejected.
pub(crate) fn check_relative(path: &str) -> Result<(), &'static str> {
    if path.is_empty() {
        return Err("the path is empty");
    }
    if path.contains(['\\', ':', '\0']) {
        return Err("the path must be relative and use `/`");
    }
    if path.split('/').any(|s| matches!(s, "" | "." | "..")) {
        return Err("the path has an empty, `.` or `..` component");
    }
    if path.eq_ignore_ascii_case(MANIFEST_FILE) {
        return Err("the manifest is not a data file");
    }
    Ok(())
}

/// Like [`check_relative`], with `*` allowed in the file name.
pub(crate) fn check_pattern(pattern: &str) -> Result<(), &'static str> {
    check_relative(pattern)?;
    match pattern.rsplit_once('/') {
        Some((directory, _)) if directory.contains('*') => {
            Err("`*` is allowed in the file name only")
        }
        _ => Ok(()),
    }
}

/// `true` if `path` matches `pattern`, in which every `*` stands for any text without `/`.
pub(crate) fn matches_pattern(pattern: &str, path: &str) -> bool {
    let (pattern_dir, pattern_name) = pattern.rsplit_once('/').unwrap_or(("", pattern));
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    pattern_dir == dir && matches_name(pattern_name, name)
}

fn matches_name(pattern: &str, name: &str) -> bool {
    let Some((first, rest)) = pattern.split_once('*') else {
        return pattern == name;
    };
    let Some(mut remaining) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let last = parts.pop().unwrap_or("");
    for part in parts {
        match remaining.find(part) {
            Some(at) => remaining = remaining.get(at + part.len()..).unwrap_or(""),
            None => return false,
        }
    }
    remaining.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_matches_within_the_file_name_only() {
        for (pattern, path, expected) in [
            ("live_ram_*.jsonl", "live_ram_A.jsonl", true),
            ("live_ram_*.jsonl", "live_ram_.jsonl", true),
            ("live_ram_*.jsonl", "live_ram_A.report.json", false),
            ("live_ram_*.jsonl", "data/live_ram_A.jsonl", false),
            ("data/*.json", "data/a.json", true),
            ("data/*.json", "data/b/a.json", false),
            ("a*b*c", "aXbYbZc", true),
            ("a*b*c", "aXbY", false),
            ("a*a", "a", false),
            ("*", "anything", true),
            ("x.jsonl", "x.jsonl", true),
            ("x.jsonl", "X.jsonl", false),
        ] {
            assert_eq!(matches_pattern(pattern, path), expected, "{pattern} {path}");
        }
    }
}
