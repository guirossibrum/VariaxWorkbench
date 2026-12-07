//! Offline Workbench HD dialog frame encoding. These builders do not send data.
//!
//! The word inputs are already converted to 24-bit VXWORDs. Conversion from
//! slider values and button-to-transfer mapping are separate concerns.

const HEADER: [u8; 6] = [0xf0, 0, 1, 0x0c, 7, 5];
const WORD_MASK: u32 = 0x00ff_ffff;

fn frame(opcode: u8) -> Vec<u8> {
    let mut bytes = HEADER.to_vec();
    bytes.push(opcode);
    bytes
}

fn word(bytes: &mut Vec<u8>, value: u32) -> Result<(), &'static str> {
    if value > WORD_MASK {
        return Err("VXWORD exceeds 24 bits");
    }
    for shift in (0..24).step_by(4) {
        bytes.push(((value >> shift) & 0xf) as u8);
    }
    Ok(())
}

/// Build the global level read request; the original waits five seconds.
pub fn read_levels() -> Vec<u8> {
    let mut bytes = frame(0x57);
    bytes.push(0xf7);
    bytes
}

/// Decode the six words from a complete HD global-level response.
pub fn decode_levels(bytes: &[u8]) -> Result<[u32; 6], &'static str> {
    if bytes.len() != 44 || !bytes.starts_with(&HEADER) || bytes[6] != 0x57 || bytes[43] != 0xf7 {
        return Err("expected a complete Workbench HD level response");
    }
    let mut levels = [0; 6];
    for (level, nibbles) in levels.iter_mut().zip(bytes[7..43].as_chunks::<6>().0) {
        for (index, &nibble) in nibbles.iter().enumerate() {
            if nibble > 0xf {
                return Err("invalid VXWORD nibble");
            }
            *level |= u32::from(nibble) << (index * 4);
        }
    }
    Ok(levels)
}

/// Build a temporary global level update from six converted VXWORDs.
pub fn set_levels(levels: [u32; 6]) -> Result<Vec<u8>, &'static str> {
    let mut bytes = frame(0x54);
    for level in levels {
        word(&mut bytes, if level == 0 { 0x7f_ffff } else { level })?;
    }
    bytes.push(0xf7);
    Ok(bytes)
}

/// Build the global level store request.
pub fn store_levels() -> Vec<u8> {
    let mut bytes = frame(0x56);
    bytes.push(0xf7);
    bytes
}

/// Build a knob tuning request for a zero-based row.
pub fn read_tuning(index: u8) -> Vec<u8> {
    let mut bytes = frame(0x1b);
    bytes.push(index.wrapping_add(1) & 0x7f);
    bytes.push(0xf7);
    bytes
}

/// Build a knob tuning write from six pitch words and an 18-byte name.
/// Names are truncated or space padded as in StringToVXWORDArray.
pub fn write_tuning(index: u8, pitches: [u32; 6], name: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut bytes = frame(0x3d);
    bytes.push(index.wrapping_add(1) & 0x7f);
    for pitch in pitches {
        word(&mut bytes, pitch)?;
    }
    let mut padded = [b' '; 18];
    let length = name
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(name.len())
        .min(18);
    padded[..length].copy_from_slice(&name[..length]);
    for chars in padded.as_chunks::<3>().0 {
        let value = u32::from(chars[0]) << 16 | u32::from(chars[1]) << 8 | u32::from(chars[2]);
        word(&mut bytes, value)?;
    }
    bytes.push(0xf7);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_level_frames_use_hd_header_nibbles_and_zero_sentinel() {
        assert_eq!(read_levels(), [0xf0, 0, 1, 12, 7, 5, 0x57, 0xf7]);
        assert_eq!(store_levels(), [0xf0, 0, 1, 12, 7, 5, 0x56, 0xf7]);
        let bytes = set_levels([0, 0x123456, 1, 0x7fffff, 0xffffff, 42]).unwrap();
        assert_eq!(bytes.len(), 44);
        assert_eq!(&bytes[7..13], &[15, 15, 15, 15, 15, 7]);
        assert_eq!(&bytes[13..19], &[6, 5, 4, 3, 2, 1]);
        assert_eq!(bytes[43], 0xf7);
        let mut reply = bytes.clone();
        reply[6] = 0x57;
        assert_eq!(
            decode_levels(&reply).unwrap(),
            [0x7fffff, 0x123456, 1, 0x7fffff, 0xffffff, 42]
        );
        reply[7] = 16;
        assert!(decode_levels(&reply).is_err());
        assert!(decode_levels(&reply[..43]).is_err());
        assert!(set_levels([0x1000000; 6]).is_err());
    }

    #[test]
    fn tuning_frames_use_slot_and_pitch_then_name_words() {
        assert_eq!(read_tuning(0), [0xf0, 0, 1, 12, 7, 5, 0x1b, 1, 0xf7]);
        let bytes = write_tuning(7, [0x800001, 0, 1, 0xffffff, 0x123456, 0x7fffff], b"Ab").unwrap();
        assert_eq!(bytes.len(), 81);
        assert_eq!(&bytes[..8], &[0xf0, 0, 1, 12, 7, 5, 0x3d, 8]);
        assert_eq!(&bytes[8..14], &[1, 0, 0, 0, 0, 8]);
        assert_eq!(&bytes[44..50], &[0, 2, 2, 6, 1, 4]);
        assert_eq!(bytes[80], 0xf7);
        assert!(write_tuning(0, [0x1000000; 6], b"").is_err());
    }
}
