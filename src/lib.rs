//! FLP → FLM conversion engine.
//!
//! The browser owns file selection and downloads. Binary parsing and format
//! transformations live here so the same core can be tested natively and in WASM.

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
