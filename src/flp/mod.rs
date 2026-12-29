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


#[derive(Serialize)]
struct FlpNote {
    slide: bool,
    pos: f64,
    ch: u16,
    len: f64,
    key: u16,
    vel: u8,
}

#[derive(Serialize)]
struct PlaylistItem {
    ch: Option<u16>,
    pos: f64,
    pat: Option<u16>,
    len: f64,
    muted: bool,
    off: f64,
    #[serde(rename = "startMs")]
    start_ms: f64,
}

#[derive(Serialize)]
struct ChannelLevel {
    pan: i32,
    vol: u32,
}

#[derive(Serialize)]
pub struct ParsedFlp {
    tempo: Option<f64>,
    ppq: u16,
    pats: Vec<(u16, Vec<FlpNote>)>,
    names: Vec<(u16, String)>,
    items: Vec<PlaylistItem>,
    plugins: Vec<(u16, String)>,
    data: Vec<(u16, Vec<u8>)>,
    levels: Vec<(u16, ChannelLevel)>,
    samples: Vec<(u16, String)>,
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let units = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
    String::from_utf16_lossy(&units.collect::<Vec<_>>()).replace('\0', "")
}

/// Full FLP event parser used by the browser converter.
/// Unknown events are skipped byte-for-byte; known conversion events are decoded.
pub fn parse_project(data: &[u8]) -> Result<ParsedFlp, String> {
    if data.len() < 22 || &data[..4] != b"FLhd" || &data[14..18] != b"FLdt" {
        return Err("No parece un proyecto FLP válido (faltan FLhd/FLdt).".into());
    }
    let header_size = u32le(data, 4);
    if header_size != 6 {
        return Err(format!("Tamaño FLhd inesperado: {header_size}."));
    }
    let ppq = u16le(data, 12);
    if ppq == 0 { return Err("El proyecto FLP tiene PPQ cero.".into()); }
    let chunk_size = u32le(data, 18) as usize;
    let end = 22usize.checked_add(chunk_size).filter(|v| *v <= data.len())
        .ok_or_else(|| "El bloque FLdt está truncado o tiene un tamaño inválido.".to_string())?;

    let mut pos = 22usize;
    let mut pattern: u16 = 1;
    let mut channel: Option<u16> = None;
    let mut tempo = None;
    let mut pats: Vec<(u16, Vec<FlpNote>)> = Vec::new();
    let mut names: Vec<(u16, String)> = Vec::new();
    let mut items = Vec::new();
    let mut plugins: Vec<(u16, String)> = Vec::new();
    let mut plugin_data: Vec<(u16, Vec<u8>)> = Vec::new();
    let mut levels: Vec<(u16, ChannelLevel)> = Vec::new();
    let mut samples: Vec<(u16, String)> = Vec::new();

    while pos < end {
        let event = data[pos];
        pos += 1;
        let length = event_length(&data[..end], &mut pos, event)?;
        let payload_end = pos.checked_add(length)
            .filter(|v| *v <= end)
            .ok_or_else(|| format!("El evento FLP {event} excede el bloque de datos."))?;
        let payload = &data[pos..payload_end];

        match event {
            64 if payload.len() >= 2 => channel = Some(u16le(payload, 0)),
            65 if payload.len() >= 2 => pattern = u16le(payload, 0),
            156 if payload.len() >= 4 => {
                let value = u32le(payload, 0) as f64 / 1000.0;
                if value > 0.0 { tempo = Some(value); }
            }
            203 if channel.is_some() => {
                let id = channel.unwrap();
                if !names.iter().any(|(key, _)| *key == id) {
                    names.push((id, decode_utf16le(payload)));
                }
            }
            201 if channel.is_some() => {
                let id = channel.unwrap();
                if !plugins.iter().any(|(key, _)| *key == id) {
                    plugins.push((id, decode_utf16le(payload)));
                }
            }
            213 if channel.is_some() => {
                let id = channel.unwrap();
                if !plugin_data.iter().any(|(key, _)| *key == id) {
                    plugin_data.push((id, payload.to_vec()));
                }
            }
            219 if channel.is_some() && payload.len() >= 8 => {
                let id = channel.unwrap();
                if !levels.iter().any(|(key, _)| *key == id) {
                    levels.push((id, ChannelLevel {
                        pan: i32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]),
                        vol: u32le(payload, 4),
                    }));
                }
            }
            196 if channel.is_some() => {
                let id = channel.unwrap();
                if !samples.iter().any(|(key, _)| *key == id) {
                    samples.push((id, decode_utf16le(payload)));
                }
            }
            224 => {
                let mut notes = Vec::new();
                for p in (0..payload.len()).step_by(24) {
                    if p + 24 > payload.len() { break; }
                    notes.push(FlpNote {
                        slide: u16le(payload, p + 4) & 8 != 0,
                        pos: u32le(payload, p) as f64 / ppq as f64,
                        ch: u16le(payload, p + 6),
                        len: u32le(payload, p + 8) as f64 / ppq as f64,
                        key: u16le(payload, p + 12),
                        vel: payload[p + 21],
                    });
                }
                if !notes.is_empty() {
                    if let Some((_, existing)) = pats.iter_mut().find(|(id, _)| *id == pattern) {
                        existing.extend(notes);
                    } else {
                        pats.push((pattern, notes));
                    }
                }
            }
            233 if !payload.is_empty() => {
                let mut chosen = None;
                for size in [88usize, 80, 60, 32] {
                    if payload.len() % size != 0 { continue; }
                    let records = payload.len() / size;
                    let mut markers = 0usize;
                    for k in 0..records {
                        let p = k * size;
                        let a = u16le(payload, p + 4);
                        let b = u16le(payload, p + 6);
                        if a == 20480 || (size == 32 && a == 0 && b == 20480) {
                            markers += 1;
                        }
                    }
                    if markers == records { chosen = Some(size); break; }
                }
                let size = chosen.ok_or_else(|| {
                    format!("DIAGNÓSTICO PLAYLIST: el evento FLP 233 contiene {} bytes y no coincide con los registros conocidos (88/80/60/32 bytes).", payload.len())
                })?;
                for p in (0..payload.len()).step_by(size) {
                    let raw_id = u16le(payload, p + 6);
                    let start_ms = if raw_id <= 20480 && size != 88 {
                        let bits = u32le(payload, p + 24);
                        let value = f32::from_bits(bits);
                        if value > 0.0 { value as f64 } else { 0.0 }
                    } else { 0.0 };
                    let off = if size == 88 { 0.0 } else {
                        i32::from_le_bytes([payload[p+24], payload[p+25], payload[p+26], payload[p+27]]).max(0) as f64 / ppq as f64
                    };
                    items.push(PlaylistItem {
                        ch: if raw_id > 20480 { None } else { Some(raw_id) },
                        pos: u32le(payload, p) as f64 / ppq as f64,
                        pat: if raw_id > 20480 { Some(raw_id - 20480) } else { None },
                        len: u32le(payload, p + 8) as f64 / ppq as f64,
                        muted: u16le(payload, p + 18) & 0x2000 != 0,
                        off,
                        start_ms,
                    });
                }
            }
            _ => {}
        }
        pos = payload_end;
    }

    Ok(ParsedFlp { tempo, ppq, pats, names, items, plugins, data: plugin_data, levels, samples })
}
