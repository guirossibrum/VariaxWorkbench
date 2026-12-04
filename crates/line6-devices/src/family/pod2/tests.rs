use super::*;

fn fixture(prefix: &[u8]) -> (Vec<u8>, [u8; TONE_BYTES]) {
    let mut packed = std::array::from_fn(|i| (i as u8).wrapping_mul(19).wrapping_add(0xe3));
    packed[55..].copy_from_slice(b"Synthetic Tone  ");
    let mut frame = vec![0xf0, 0x00, 0x01, 0x0c, 0x01];
    frame.extend_from_slice(prefix);
    frame.extend(packed.iter().flat_map(|byte| [byte >> 4, byte & 0x0f]));
    frame.push(0xf7);
    (frame, packed)
}

#[test]
fn working_reply_preserves_every_payload_byte_and_the_source_identity() {
    let (frame, packed) = fixture(&[0x01, 0x01, 0x00]);
    for (id, product) in [
        (768, Product::Pod20),
        (1024, Product::PodPro),
        (512, Product::FlextoneII),
    ] {
        let request = ReadRequest::new(product, id, ReadTarget::Working).unwrap();
        assert_eq!(request.bytes(), [0xf0, 0x00, 0x01, 0x0c, 0x01, 0, 1, 0xf7]);
        let tone = request.decode_reply(&frame).unwrap();
        assert_eq!(tone.source, product);
        assert_eq!(tone.location, ReadTarget::Working);
        assert_eq!(tone.packed, packed);
    }
    assert_eq!(ReadRequest::REPLY_TIMEOUT.as_millis(), 1000);
}

#[test]
fn keeps_distinct_members_and_refuses_unknown_or_wrong_ones_before_a_request() {
    for (id, product) in PRODUCTS {
        for (other_id, _) in PRODUCTS {
            assert_eq!(
                ReadRequest::new(product, other_id, ReadTarget::Working).is_ok(),
                id == other_id
            );
        }
        for unknown_id in [0, 1, 0x0100, 0x0003_000a] {
            assert!(ReadRequest::new(product, unknown_id, ReadTarget::Working).is_err());
        }
    }
}

#[test]
fn all_slots_are_zero_based_and_replies_match_the_requested_location() {
    for index in 0..36 {
        let slot = Slot::new(0, index).unwrap();
        let request = ReadRequest::new(Product::Pod20, 768, ReadTarget::Stored(slot)).unwrap();
        let address = index as u8;
        assert_eq!(
            request.bytes(),
            [0xf0, 0x00, 0x01, 0x0c, 0x01, 0, 0, address, 0xf7]
        );
        let (frame, packed) = fixture(&[0x01, 0x00, address, 0x00]);
        let tone = request.decode_reply(&frame).unwrap();
        assert_eq!(tone.location, ReadTarget::Stored(slot));
        assert_eq!(tone.packed, packed);

        let (other_slot, _) = fixture(&[0x01, 0x00, (address + 1) % 36, 0x00]);
        assert!(request.decode_reply(&other_slot).is_err());
        assert!(
            request
                .decode_reply(&fixture(&[0x01, 0x01, 0x00]).0)
                .is_err()
        );
    }
    for (bank, slot) in [(0, 36), (0, 255), (1, 0), (usize::MAX, usize::MAX)] {
        assert!(Slot::new(bank, slot).is_err());
    }
}

#[test]
fn rejects_truncated_oversized_wrong_family_and_non_nibble_frames() {
    let request = ReadRequest::new(Product::Pod20, 768, ReadTarget::Working).unwrap();
    let (frame, _) = fixture(&[0x01, 0x01, 0x00]);
    for length in 0..frame.len() {
        assert!(request.decode_reply(&frame[..length]).is_err());
    }

    let mut oversized = frame.clone();
    oversized.insert(8, 0);
    assert!(request.decode_reply(&oversized).is_err());
    assert!(
        request
            .decode_reply(&fixture(&[0x01, 0x00, 0, 0]).0)
            .is_err()
    );

    let last = frame.len() - 1;
    for (offset, byte) in [
        (4, 0x03),
        (5, 0x74),
        (7, 1),
        (8, 0x10),
        (9, 0x7f),
        (last, 0),
    ] {
        let mut malformed = frame.clone();
        malformed[offset] = byte;
        assert!(request.decode_reply(&malformed).is_err());
    }
}
