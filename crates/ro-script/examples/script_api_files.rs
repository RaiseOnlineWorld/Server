//! Writes the files made from the table of script functions: `cargo run -p ro-script --example
//! script_api_files`.

use std::fs;
use std::path::Path;

use ro_script::api::{function_page, type_file};
use ro_script::event::docs::{event_function_page, event_type_file};

fn main() -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::write(root.join("scripts/lua/types/quest.d.luau"), type_file())?;
    fs::write(root.join("docs/tools/script-functions.md"), function_page())?;
    fs::write(
        root.join("scripts/lua/types/event.d.luau"),
        event_type_file(),
    )?;
    fs::write(
        root.join("docs/tools/event-script-functions.md"),
        event_function_page(),
    )
}
