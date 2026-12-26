//! The stamp of the snapshot and mapping files this binary is built with (data review N-2): the boot
//! compares it with the one `ro-import` wrote into the database (`boot::content_source`). It is built
//! in here and not in `ro-db`, so that a changed mapping rebuilds this crate only.

use std::path::Path;
use std::{fs, io};

#[path = "../ro-db/src/content_stamp.rs"]
mod content_stamp;

const BUILDS: &str = "../../data/builds";
const MAPPING: &str = "../../docs/data/mapping";

#[allow(
    clippy::print_stdout,
    reason = "build scripts talk to cargo through stdout"
)]
fn main() -> io::Result<()> {
    let mapping = Path::new(MAPPING);
    println!("cargo::rerun-if-changed={MAPPING}");
    println!("cargo::rerun-if-changed=../ro-db/src/content_stamp.rs");
    let mut stamps = Vec::new();
    for entry in fs::read_dir(BUILDS)? {
        let folder = entry?.path();
        let manifest = folder.join("manifest.toml");
        if !manifest.is_file() {
            continue;
        }
        println!("cargo::rerun-if-changed={}", manifest.display());
        let build = folder
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        stamps.push(format!(
            "{build}={}",
            content_stamp::content_stamp(&manifest, mapping)?
        ));
    }
    stamps.sort();
    println!("cargo::rustc-env=RO_CONTENT_STAMPS={}", stamps.join(";"));
    Ok(())
}
