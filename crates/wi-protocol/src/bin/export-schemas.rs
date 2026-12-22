use schemars::schema_for;
use std::fs;
use std::path::{Path, PathBuf};
use wi_protocol::{
    ControlCenterState, ExplorerInvokeParams, HotkeyBinding, JsonRpcRequest, JsonRpcResponse,
    StatsSnapshot, SummaryRecord,
};

fn write_schema(dir: &Path, name: &str, json: String) {
    let path = dir.join(format!("{name}.schema.json"));
    fs::write(&path, json).unwrap_or_else(|e| panic!("failed to write {}: {e}", path.display()));
}

fn main() {
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("schemas");
    fs::create_dir_all(&out_dir).expect("create schemas dir");

    write_schema(
        &out_dir,
        "jsonrpc-request",
        serde_json::to_string_pretty(&schema_for!(JsonRpcRequest)).expect("serialize"),
    );
    write_schema(
        &out_dir,
        "jsonrpc-response",
        serde_json::to_string_pretty(&schema_for!(JsonRpcResponse)).expect("serialize"),
    );
    write_schema(
        &out_dir,
        "control-center-state",
        serde_json::to_string_pretty(&schema_for!(ControlCenterState)).expect("serialize"),
    );
    write_schema(
        &out_dir,
        "summary-record",
        serde_json::to_string_pretty(&schema_for!(SummaryRecord)).expect("serialize"),
    );
    write_schema(
        &out_dir,
        "stats-snapshot",
        serde_json::to_string_pretty(&schema_for!(StatsSnapshot)).expect("serialize"),
    );
    write_schema(
        &out_dir,
        "explorer-invoke",
        serde_json::to_string_pretty(&schema_for!(ExplorerInvokeParams)).expect("serialize"),
    );
    write_schema(
        &out_dir,
        "hotkey-binding",
        serde_json::to_string_pretty(&schema_for!(HotkeyBinding)).expect("serialize"),
    );

    println!("Exported 7 JSON schemas to {}", out_dir.display());
}
