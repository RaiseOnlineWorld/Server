//! The JSON schema of the base-layer catalog files, for editors.

use crate::model::CatalogFile;

/// The schema as pretty-printed JSON with a final newline.
pub fn schema_json() -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string_pretty(&schemars::schema_for!(CatalogFile))?;
    text.push('\n');
    Ok(text)
}
