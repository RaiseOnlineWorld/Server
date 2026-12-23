use std::path::Path;

use ro_codegen::schema::schema_json;

#[test]
fn committed_schema_is_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/schema.json");
    let committed = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    assert!(
        committed == schema_json().unwrap(),
        "catalog/schema.json is out of date, run: cargo run -p ro-codegen -- schema"
    );
}

#[test]
fn schema_describes_every_table_and_rejects_unknown_keys() {
    let schema: serde_json::Value = serde_json::from_str(&schema_json().unwrap()).unwrap();
    let tables = schema["properties"].as_object().unwrap();
    for table in [
        "enum", "struct", "opcode", "class", "rpc", "nmt", "packet", "constant", "fact",
    ] {
        assert!(tables.contains_key(table), "{table}");
    }
    assert_eq!(schema["additionalProperties"], false);
    for (name, definition) in schema["$defs"].as_object().unwrap() {
        if let Some(properties) = definition["properties"].as_object() {
            assert_eq!(definition["additionalProperties"], false, "{name}");
            if properties.contains_key("source") {
                let required = definition["required"].as_array().unwrap();
                assert!(required.contains(&"source".into()), "{name}");
                assert!(required.contains(&"status".into()), "{name}");
            }
        }
    }
}
