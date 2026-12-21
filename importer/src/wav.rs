use serde_json::{Value, json};

// PCM WAV with one fmt and one data chunk. Optional RIFF chunks are skipped.
pub fn parse(bytes: &[u8]) -> Option<Value> {
    let u16_at = |data: &[u8], offset: usize| {
        Some(u16::from_le_bytes(
            data.get(offset..offset + 2)?.try_into().ok()?,
        ))
    };
    let u32_at = |data: &[u8], offset: usize| {
        Some(u32::from_le_bytes(
            data.get(offset..offset + 4)?.try_into().ok()?,
        ))
    };
    if bytes.get(8..12)? != b"WAVE" || u32_at(bytes, 4)? as usize != bytes.len().checked_sub(8)? {
        return None;
    }
    let mut remaining = bytes.get(12..)?;
    let mut rate = None;
    let mut data = None;
    while !remaining.is_empty() {
        let id = remaining.get(..4)?;
        let size = u32_at(remaining, 4)? as usize;
        let payload = remaining.get(8..8usize.checked_add(size)?)?;
        match id {
            b"fmt " if rate.is_none() && size == 16 => {
                let hz = u32_at(payload, 4)?;
                if u16_at(payload, 0)? != 1
                    || u16_at(payload, 2)? != 1
                    || !(8000..=48000).contains(&hz)
                    || u32_at(payload, 8)? != hz * 2
                    || u16_at(payload, 12)? != 2
                    || u16_at(payload, 14)? != 16
                {
                    return None;
                }
                rate = Some(hz);
            }
            b"data" if data.is_none() => data = Some(payload),
            b"fmt " | b"data" => return None,
            _ => {}
        }
        remaining = remaining.get(8usize.checked_add(size.checked_next_multiple_of(2)?)?..)?;
    }
    let rate = rate?;
    let data = data?;
    if data.is_empty() || !data.len().is_multiple_of(2) || data.len() > rate as usize * 4 {
        return None;
    }
    let samples: Vec<_> = data
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(i16::from_le_bytes)
        .collect();
    Some(json!({"format":"wav","rate":rate,"samples":samples}))
}
