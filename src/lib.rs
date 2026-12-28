//! FLP → FLM conversion engine.
//!
//! Binary inspection follows the proven FLP container/event layout used by
//! the preserved HTML V4 loader. Conversion stages can share this parser.

mod dwp;
mod flm;
mod flp;
mod wav;
mod downgrader;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[wasm_bindgen]
pub fn inspect_flp_header(data: &[u8]) -> String {
    serde_json::to_string(&flp::inspect_header(data))
        .unwrap_or_else(|_| "{\"valid\":false,\"error\":\"Could not serialize result\"}".into())
}
