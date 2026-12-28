//! FL Studio project (FLP) parser.
//!
//! The layout and event decoding follow the loader in the preserved HTML V4
//! converter: FLhd (14-byte header), FLdt chunk header, then encoded events.

use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Serialize)]
pub struct FlpHeader {
    pub valid: bool,
    pub signature: String,
    pub header_size: Option<u32>,
    pub format_version: Option<u16>,
    /// Value stored in the FLhd header. This is not the number of parsed tracks.
    pub channel_count: Option<u16>,
    pub ppq: Option<u16>,
    pub data_chunk_size: Option<u32>,
    pub event_count: usize,
    pub parsed_channel_count: usize,
    pub note_event_count: usize,
    pub playlist_event_count: usize,
    pub tempo: Option<f64>,
    pub error: Option<String>,
}

impl FlpHeader {
    fn fail(signature: String, header_size: Option<u32>, format_version: Option<u16>,
            channel_count: Option<u16>, ppq: Option<u16>, data_chunk_size: Option<u32>,
            message: impl Into<String>) -> Self {
        Self {
            valid: false, signature, header_size, format_version, channel_count, ppq,
            data_chunk_size, event_count: 0, parsed_channel_count: 0,
            note_event_count: 0, playlist_event_count: 0, tempo: None,
            error: Some(message.into()),
        }
    }
}

fn u16le(b: &[u8], p: usize) -> u16 { u16::from_le_bytes([b[p], b[p + 1]]) }
fn u32le(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]])
}

/// Decode one FLP event length using the same encoding as HTML V4.
fn event_length(data: &[u8], pos: &mut usize, code: u8) -> Result<usize, String> {
    if code < 64 { return Ok(1); }
    if code < 128 { return Ok(2); }
    if code == 172 { return Ok(3); }
    if code < 192 { return Ok(4); }

    let mut length = 0usize;
    let mut shift = 0u32;
    loop {
        if *pos >= data.len() { return Err("Truncated variable-length event size".into()); }
        let byte = data[*pos];
        *pos += 1;
        if shift >= usize::BITS || ((byte & 0x7f) as usize).checked_shl(shift).is_none() {
            return Err("FLP event size overflows".into());
        }
        length = length.checked_add(((byte & 0x7f) as usize) << shift)
            .ok_or_else(|| "FLP event size overflows".to_string())?;
        if byte & 0x80 == 0 { break; }
        shift += 7;
        if shift > 28 { return Err("Invalid variable-length event size".into()); }
    }
    Ok(length)
}

/// Parse the FLhd/FLdt container and walk the complete event stream.
/// Event IDs and payload interpretation mirror parseFLP() in HTML V4.
pub fn inspect_header(data: &[u8]) -> FlpHeader {
    let signature = if data.len() >= 4 {
        String::from_utf8_lossy(&data[..4]).into_owned()
    } else { String::new() };

    if data.len() < 22 {
        return FlpHeader::fail(signature, None, None, None, None, None,
            "File is too small for the complete FLhd and FLdt headers");
    }
    if &data[..4] != b"FLhd" {
        return FlpHeader::fail(signature, None, None, None, None, None, "Missing FLhd signature");
    }

    let header_size = u32le(data, 4);
    let version = u16le(data, 8);
    let channels = u16le(data, 10);
    let ppq = u16le(data, 12);

    if header_size != 6 {
        return FlpHeader::fail(signature, Some(header_size), Some(version), Some(channels),
            Some(ppq), None, format!("Unexpected FLhd header size: {header_size}; expected 6"));
    }
    if &data[14..18] != b"FLdt" {
        return FlpHeader::fail(signature, Some(header_size), Some(version), Some(channels),
            Some(ppq), None, "Missing FLdt data chunk after FLhd header");
    }

    let chunk_size = u32le(data, 18);
    let start = 22usize;
    let end = match start.checked_add(chunk_size as usize) {
        Some(v) if v <= data.len() => v,
        _ => return FlpHeader::fail(signature, Some(header_size), Some(version), Some(channels),
            Some(ppq), Some(chunk_size), "FLdt chunk is truncated or has an invalid size"),
    };
    if ppq == 0 {
        return FlpHeader::fail(signature, Some(header_size), Some(version), Some(channels),
            Some(ppq), Some(chunk_size), "Invalid PPQ value (zero)");
    }

    let mut pos = start;
    let mut event_count = 0usize;
    let mut note_event_count = 0usize;
    let mut playlist_event_count = 0usize;
    let mut current_channel: Option<u16> = None;
    let mut parsed_channels = BTreeSet::new();
    let mut tempo = None;

    while pos < end {
        let code = data[pos];
        pos += 1;
        let length = match event_length(&data[..end], &mut pos, code) {
            Ok(n) => n,
            Err(e) => return FlpHeader::fail(signature, Some(header_size), Some(version),
                Some(channels), Some(ppq), Some(chunk_size), e),
        };
        let payload_end = match pos.checked_add(length) {
            Some(v) if v <= end => v,
            _ => return FlpHeader::fail(signature, Some(header_size), Some(version),
                Some(channels), Some(ppq), Some(chunk_size),
                format!("Event {code} extends beyond the FLdt chunk")),
        };

        match code {
            64 if length >= 2 => {
                let id = u16le(data, pos);
                current_channel = Some(id);
                parsed_channels.insert(id);
            }
            156 if length >= 4 => {
                let raw = u32le(data, pos);
                if raw > 0 { tempo = Some(raw as f64 / 1000.0); }
            }
            224 if length > 0 => {
                if length % 24 != 0 {
                    return FlpHeader::fail(signature, Some(header_size), Some(version),
                        Some(channels), Some(ppq), Some(chunk_size),
                        "Note event payload is not a multiple of 24 bytes");
                }
                note_event_count += length / 24;
            }
            233 if length > 0 => playlist_event_count += 1,
            _ => {}
        }

        // Keep the channel variable meaningful for parity with the V4 loader:
        // event 64 selects the channel to which following name/plugin/data events belong.
        let _selected_channel = current_channel;
        event_count += 1;
        pos = payload_end;
    }

    FlpHeader {
        valid: true, signature, header_size: Some(header_size),
        format_version: Some(version), channel_count: Some(channels), ppq: Some(ppq),
        data_chunk_size: Some(chunk_size), event_count,
        parsed_channel_count: parsed_channels.len(), note_event_count,
        playlist_event_count, tempo, error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_v4_container_layout() {
        let mut b = Vec::new();
        b.extend_from_slice(b"FLhd");
        b.extend_from_slice(&6u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&96u16.to_le_bytes());
        b.extend_from_slice(b"FLdt");
        b.extend_from_slice(&0u32.to_le_bytes());
        let result = inspect_header(&b);
        assert!(result.valid, "{:?}", result.error);
        assert_eq!(result.ppq, Some(96));
        assert_eq!(result.channel_count, Some(4));
        assert_eq!(result.event_count, 0);
    }

    #[test]
    fn rejects_truncated_data_chunk() {
        let mut b = Vec::new();
        b.extend_from_slice(b"FLhd");
        b.extend_from_slice(&6u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&96u16.to_le_bytes());
        b.extend_from_slice(b"FLdt");
        b.extend_from_slice(&10u32.to_le_bytes());
        let result = inspect_header(&b);
        assert!(!result.valid);
        assert!(result.error.unwrap().contains("truncated"));
    }
}
