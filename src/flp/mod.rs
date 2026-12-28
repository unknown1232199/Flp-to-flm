//! FL Studio project (FLP) parsing.

use serde::Serialize;

#[derive(Serialize)]
pub struct FlpHeader {
    pub valid: bool,
    pub signature: String,
    pub header_size: Option<u32>,
    pub format_version: Option<u16>,
    pub channel_count: Option<u16>,
    pub error: Option<String>,
}

/// Inspect the standard FLhd header without modifying the source bytes.
pub fn inspect_header(data: &[u8]) -> FlpHeader {
    if data.len() < 12 {
        return FlpHeader {
            valid: false, signature: String::new(), header_size: None,
            format_version: None, channel_count: None,
            error: Some("File is too small to contain an FLP header".into()),
        };
    }

    let signature = String::from_utf8_lossy(&data[..4]).into_owned();
    if &data[..4] != b"FLhd" {
        return FlpHeader {
            valid: false, signature, header_size: None, format_version: None,
            channel_count: None, error: Some("Missing FLhd signature".into()),
        };
    }

    let header_size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    if header_size < 4 || data.len() < 8 + header_size as usize {
        return FlpHeader {
            valid: false, signature, header_size: Some(header_size),
            format_version: None, channel_count: None,
            error: Some("Invalid or incomplete FLP header".into()),
        };
    }

    FlpHeader {
        valid: true,
        signature,
        header_size: Some(header_size),
        format_version: Some(u16::from_le_bytes([data[8], data[9]])),
        channel_count: Some(u16::from_le_bytes([data[10], data[11]])),
        error: None,
    }
}
