//! The legacy UDP converters: classes, structs, RPCs, NMT and constants.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests"
)]

#[path = "../common/mod.rs"]
mod common;

mod classes;
mod full;
mod nmt;
mod rpcs;

use std::path::PathBuf;

use common::fx;
use ro_codegen::legacy::rpc::{RpcImport, RpcSources, convert_rpc};
use ro_codegen::legacy::udp::{UdpImport, UdpSources, convert_udp};
use ro_codegen::legacy::ue::{EnumEntry, enums_in};
use ro_codegen::model::{Rpc, RpcParam};

// ---------------------------------------------------------------- samples

pub fn udp_dir() -> PathBuf {
    fx("legacy").join("udp")
}

pub fn sample(name: &str) -> String {
    std::fs::read_to_string(udp_dir().join(name)).unwrap()
}

pub fn sample_enums() -> Vec<EnumEntry> {
    enums_in(&udp_dir().join("enums")).unwrap()
}

/// A synthetic channel map of the Dorion capture: one channel per class, opened in `frame`, with the
/// archetype export of the class. No value of a capture.
pub fn channel_map(opens: &[(u32, u64, &str)]) -> String {
    let channels: Vec<serde_json::Value> = opens
        .iter()
        .map(|(ch, frame, class)| {
            serde_json::json!({
                "chIdx": ch,
                "lifetimes": [{
                    "openFrame": frame,
                    "className": class,
                    "exports": [
                        { "path": format!("/Game/Test/{class}.Default__{class}"), "checksum": 0x0102_0304 }
                    ],
                }],
            })
        })
        .collect();
    serde_json::json!({ "pcap": "zone-20261204-141121-multi_00001_x.pcap", "channels": channels })
        .to_string()
}

pub const STATIC: &str = r#"{"_about": "test", "byChecksum": {
    "16909060": {"className": "MerchantProxyLite_C", "cmdTableClass": "MerchantProxyLite_C", "kind": "actor", "evidence": "test"},
    "3400199742": {"className": "BehaviorComponent", "cmdTableClass": null, "kind": "subobject", "evidence": "pcap frame 1 ch=2 export 3:X"}
}}"#;

pub struct Udp {
    pub class_net: String,
    pub cmd: String,
    pub handle_values: String,
    pub dump: String,
    pub sdk: String,
}

pub fn udp_texts() -> Udp {
    Udp {
        class_net: sample("class-net-field-tables-sample.json"),
        cmd: sample("replayout-cmd-tables-sample.json"),
        handle_values: sample("handle-value-matrix-sample.json"),
        dump: sample("dump-udp-sample.jsonl"),
        sdk: sample("sdk-udp-sample.h"),
    }
}

pub fn convert_sample_udp(t: &Udp, map: Option<&str>) -> UdpImport {
    let src = UdpSources {
        class_net: &t.class_net,
        cmd: &t.cmd,
        handle_values: Some(&t.handle_values),
        static_classes: STATIC,
        dump: &t.dump,
        sdk: &t.sdk,
        channel_map: map,
    };
    convert_udp(&src, &sample_enums()).unwrap()
}

pub fn rpc_sources<'a>(
    class_net: &'a str,
    registry: &'a str,
    values: &'a str,
    types: &'a str,
) -> RpcSources<'a> {
    RpcSources {
        registry,
        values,
        class_net,
        rpc_types: types,
        sequence: None,
        channel_map: None,
    }
}

pub fn sample_rpcs() -> RpcImport {
    let (net, reg, val, ty) = (
        sample("class-net-field-tables-sample.json"),
        sample("c2s-rpc-registry-sample.json"),
        sample("rpc-value-matrix-sample.json"),
        sample("rpc-param-types-live-sample.json"),
    );
    convert_rpc(&rpc_sources(&net, &reg, &val, &ty), &sample_enums()).unwrap()
}

pub fn rpc<'a>(import: &'a RpcImport, class: &str, name: &str) -> &'a Rpc {
    import
        .rpcs
        .iter()
        .find(|r| r.class == class && r.name == name)
        .unwrap_or_else(|| panic!("{class}.{name} missing"))
}

pub fn param<'a>(r: &'a Rpc, name: &str) -> &'a RpcParam {
    r.params
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("{} {name} missing", r.name))
}
