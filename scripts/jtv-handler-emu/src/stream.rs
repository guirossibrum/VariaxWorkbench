//! Bounded offline construction of the source-qualified type-0 stream.

use super::{REGION_MAX_BYTES, nibble_word};

const CHUNK: usize = 0x4000;
// The original splits a run pair at the cap (#558).
const KEEP_RUN_PAIR_IN_CHUNK: bool = false;

/// Upper bound for one region: every byte can expand to two RLE bytes.
/// Reserve a byte per chunk for a run pair that cannot straddle the boundary.
const MAX_STREAM: usize =
    20 + (2 * REGION_MAX_BYTES).div_ceil(CHUNK - 1) * ((CHUNK * 8).div_ceil(7) + 2) + 7;

/// Each item is one logical host send: prelude, packed chunks, then trailer.
pub(super) fn build(region: &[u8]) -> Result<Vec<Vec<u8>>, &'static str> {
    build_with_boundary(region, KEEP_RUN_PAIR_IN_CHUNK)
}

fn build_with_boundary(region: &[u8], keep_run_pair: bool) -> Result<Vec<Vec<u8>>, &'static str> {
    if region.is_empty() || region.len() > REGION_MAX_BYTES {
        return Err("region must contain 1..=262144 bytes");
    }
    let mut prelude = vec![0xf0, 0, 1, 0x0c, 0x07, 0x05, 0x5d];
    prelude.extend_from_slice(&nibble_word(region.len() as u32));
    prelude.extend_from_slice(&nibble_word(CHUNK as u32));
    prelude.push(1);
    let mut frames = vec![prelude];
    let mut chunk = Vec::with_capacity(CHUNK);
    let mut cursor = 0;
    while cursor < region.len() {
        let value = region[cursor];
        let run = if value == 0 || value == 0xff {
            region[cursor..]
                .iter()
                .take(254)
                .take_while(|&&byte| byte == value)
                .count()
        } else {
            1
        };
        let size = if value == 0 || value == 0xff { 2 } else { 1 };
        let token = [value, run as u8];
        // The original opens another chunk only if raw input remains. If the
        // final run overflows the cap, its held count is consequently lost.
        let final_overflow =
            !keep_run_pair && size == 2 && chunk.len() == CHUNK - 1 && cursor + run == region.len();
        emit_token(
            &mut chunk,
            &mut frames,
            &token[..if final_overflow { 1 } else { size }],
            keep_run_pair,
        );
        cursor += run;
    }
    if !chunk.is_empty() {
        frames.push(pack_chunk(&chunk));
    }
    let sum = region
        .iter()
        .fold(0u32, |sum, &byte| sum.wrapping_add(byte as u32))
        & 0xff_ffff;
    let mut trailer = nibble_word(sum).to_vec();
    trailer.push(0xf7);
    frames.push(trailer);
    if frames.iter().map(Vec::len).sum::<usize>() > MAX_STREAM {
        return Err("encoded region exceeds the one-region bound");
    }
    Ok(frames)
}

fn emit_token(chunk: &mut Vec<u8>, frames: &mut Vec<Vec<u8>>, token: &[u8], keep_run_pair: bool) {
    if keep_run_pair && chunk.len() + token.len() > CHUNK {
        frames.push(pack_chunk(chunk));
        chunk.clear();
    }
    for &byte in token {
        if chunk.len() == CHUNK {
            frames.push(pack_chunk(chunk));
            chunk.clear();
        }
        chunk.push(byte);
    }
}

fn pack_chunk(bytes: &[u8]) -> Vec<u8> {
    let mut packed = Vec::with_capacity((bytes.len() * 8).div_ceil(7) + 2);
    let mut bits = 0u32;
    let mut held = 0u32;
    for &byte in bytes {
        held = (held << 8) | u32::from(byte);
        bits += 8;
        while bits >= 7 {
            bits -= 7;
            packed.push(((held >> bits) & 0x7f) as u8);
        }
        held &= (1 << bits) - 1;
    }
    if bits > 0 {
        packed.push((held << (7 - bits)) as u8);
    }
    let sum = packed.iter().fold(0u8, |sum, &byte| sum.wrapping_add(byte));
    packed.extend([sum & 0x0f, sum >> 4]);
    packed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpack(frame: &[u8]) -> Vec<u8> {
        let (data, checksum) = frame.split_at(frame.len() - 2);
        let sum = data.iter().fold(0u8, |sum, &byte| sum.wrapping_add(byte));
        assert_eq!(checksum, [sum & 15, sum >> 4]);
        let mut output = Vec::new();
        let mut held = 0u32;
        let mut bits = 0u32;
        for &byte in data {
            assert!(byte < 0x80);
            held = (held << 7) | u32::from(byte);
            bits += 7;
            if bits >= 8 {
                bits -= 8;
                output.push((held >> bits) as u8);
            }
            held &= (1 << bits) - 1;
        }
        output
    }

    #[test]
    fn prelude_tail_and_checksums_are_exact() {
        let frames = build(&[0x81, 0x22, 0xff, 0xff, 0]).unwrap();
        assert_eq!(
            frames[0],
            [
                0xf0, 0, 1, 0x0c, 7, 5, 0x5d, 5, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 1
            ]
        );
        assert_eq!(unpack(&frames[1]), [0x81, 0x22, 0xff, 2, 0, 1]);
        assert_eq!(frames.last().unwrap(), &[1, 10, 2, 0, 0, 0, 0xf7]);
        assert_eq!(pack_chunk(&[0xff]), [0x7f, 0x40, 0x0f, 0x0b]);
        assert_eq!(
            pack_chunk(&[0x81, 0x22, 0x7f]),
            [0x40, 0x48, 0x4f, 0x70, 7, 4]
        );
    }

    #[test]
    fn runs_split_at_254_and_original_splits_tokens_at_chunk_boundary() {
        let mut region = vec![0x55; CHUNK - 1];
        region.extend(vec![0; 255]);
        region.push(0xff);
        let frames = build(&region).unwrap();
        assert_eq!(frames.len(), 4);
        let mut expected_first = vec![0x55; CHUNK - 1];
        expected_first.push(0);
        assert_eq!(unpack(&frames[1]), expected_first);
        assert_eq!(unpack(&frames[2]), [254, 0, 1, 0xff, 1]);
        // Rejected alternative: the original does not keep run pairs together.
        let indivisible = build_with_boundary(&region, true).unwrap();
        assert_eq!(unpack(&indivisible[1]), vec![0x55; CHUNK - 1]);
        assert_eq!(unpack(&indivisible[2]), [0, 254, 0, 1, 0xff, 1]);
    }

    #[test]
    fn final_run_count_held_past_cap_is_not_sent() {
        for value in [0, 0xff] {
            let mut region = vec![0x55; CHUNK - 1];
            region.push(value);
            let frames = build(&region).unwrap();
            assert_eq!(frames.len(), 3);
            let mut expected = vec![0x55; CHUNK - 1];
            expected.push(value);
            assert_eq!(unpack(&frames[1]), expected);
        }
    }

    #[test]
    fn all_short_tails_round_trip_and_region_limit_is_enforced() {
        for len in 1..=15 {
            let bytes: Vec<u8> = (0..len).map(|i| 0x81 + i as u8).collect();
            assert_eq!(unpack(&pack_chunk(&bytes)), bytes);
        }
        assert!(build(&[]).is_err());
        assert!(build(&vec![0x80; REGION_MAX_BYTES + 1]).is_err());
        assert!(build(&vec![0x80; REGION_MAX_BYTES]).is_ok());
        let alternating: Vec<_> = (0..REGION_MAX_BYTES)
            .map(|index| if index % 2 == 0 { 0 } else { 0xff })
            .collect();
        let frames = build(&alternating).unwrap();
        assert!(frames.iter().map(Vec::len).sum::<usize>() <= MAX_STREAM);
    }
}
