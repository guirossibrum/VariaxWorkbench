use super::*;

mod upload_workflow;

const HEAD: &[u8] = &[0, 0, 0, 3, 1, 2, 3, 4, 5, 6, 7, 8];

fn chunk(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let len = u32::try_from(payload.len()).unwrap().to_be_bytes();
    let mut bytes = [id.as_slice(), &len, payload].concat();
    if !payload.len().is_multiple_of(2) {
        bytes.push(0xa5);
    }
    bytes
}

fn container_bytes(id: &[u8; 4], kind: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    chunk(id, &[kind.as_slice(), &records.concat()].concat())
}

fn preset(slot: u8) -> Vec<u8> {
    let parameter = chunk(b"PARM", &[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, slot]);
    let body = container_bytes(b"LIST", b"BODY", &[parameter]);
    let meta = container_bytes(b"LIST", b"META", &[chunk(b"INAM", &[b'T', slot + 32, 0])]);
    container_bytes(
        b"FORM",
        b"WB2P",
        &[
            chunk(b"PINF", HEAD),
            container_bytes(b"LIST", b"PRST", &[body]),
            meta,
            chunk(b"FUTR", &[0xff]),
        ],
    )
}

fn bank_form(header: &[u8], presets: &[Vec<u8>]) -> Vec<u8> {
    container_bytes(
        b"FORM",
        b"WB2K",
        &[
            chunk(b"HEAD", header),
            container_bytes(b"LIST", b"PRST", presets),
        ],
    )
}

fn bank(index: u8) -> Vec<u8> {
    let header = [HEAD, &[index, 0, 0]].concat();
    let presets: Vec<_> = (index * 5..index * 5 + 5).map(preset).collect();
    bank_form(&header, &presets)
}

fn bundle_form(banks: &[Vec<u8>]) -> Vec<u8> {
    container_bytes(
        b"FORM",
        b"WB2B",
        &[
            chunk(b"HEAD", HEAD),
            container_bytes(b"LIST", b"BANK", banks),
        ],
    )
}

fn bundle() -> Vec<u8> {
    bundle_form(&(0..12).map(bank).collect::<Vec<_>>())
}

#[test]
fn bank_and_bundle_round_trip_with_exact_headers_padding_and_preset_order() {
    let fixture = bundle();
    let parsed = Wb2Bundle::parse(&fixture).unwrap();
    assert_eq!(parsed.header(), HEAD);
    assert_eq!(parsed.to_bytes().unwrap(), fixture);

    for (index, parsed_bank) in (0..12).zip(parsed.banks()) {
        assert_eq!(parsed_bank.header(), [HEAD, &[index, 0, 0]].concat());
        let standalone = bank(index);
        assert_eq!(parsed_bank.to_bytes().unwrap(), standalone);
        assert_eq!(
            Wb2Bank::parse(&standalone).unwrap().to_bytes().unwrap(),
            standalone
        );
        for (slot, record) in (index * 5..).zip(parsed_bank.presets()) {
            assert_eq!(record.preset().name, Some([b'T', slot + 32].as_slice()));
            assert_eq!(record.preset().parameters[0].value_bits, u32::from(slot));
            assert_eq!(record.as_bytes(), preset(slot));
        }
    }
}

#[test]
fn builds_new_files_with_reordered_records_and_zero_padding() {
    let raw = [preset(0), preset(1), preset(2), preset(3), preset(4)];
    let presets = [4, 3, 2, 1, 0].map(|slot| Wb2PresetRecord::parse(&raw[slot]).unwrap());
    let header = [HEAD, b"AB\0"].concat();
    let bank = Wb2Bank::new(&header, presets).unwrap();
    let bundle = Wb2Bundle::new(HEAD, std::array::from_fn(|_| bank.clone())).unwrap();

    let mut expected_bank = bank_form(&header, &raw.iter().rev().cloned().collect::<Vec<_>>());
    expected_bank[20 + header.len()] = 0;
    assert_eq!(bank.to_bytes().unwrap(), expected_bank);
    assert_eq!(
        bundle.to_bytes().unwrap(),
        bundle_form(&vec![expected_bank; 12])
    );
}

#[test]
fn rejects_incomplete_and_overfull_lists() {
    for count in [0, 4, 6] {
        let bytes = bank_form(HEAD, &vec![preset(0); count]);
        assert!(Wb2Bank::parse(&bytes).unwrap_err().contains("requires 5"));
    }
    for count in [0, 11, 13] {
        let bytes = bundle_form(&vec![bank(0); count]);
        assert!(
            Wb2Bundle::parse(&bytes)
                .unwrap_err()
                .contains("requires 12")
        );
    }
    let mut banks = vec![bank(0); 12];
    banks[8] = bank_form(HEAD, &vec![preset(0); 4]);
    assert!(
        Wb2Bundle::parse(&bundle_form(&banks))
            .unwrap_err()
            .contains("BANK record 9: WB2K requires 5")
    );
}

#[test]
fn rejects_wrong_form_and_list_types_or_malformed_preset() {
    let bytes = bank(0);
    assert!(Wb2Bundle::parse(&bytes).unwrap_err().contains("FORM/WB2B"));
    let mut wrong_list = bytes;
    wrong_list[44..48].copy_from_slice(b"BANK");
    assert!(
        Wb2Bank::parse(&wrong_list)
            .unwrap_err()
            .contains("LIST/PRST")
    );

    let mut banks = vec![bank(0); 12];
    banks[0][8..12].copy_from_slice(b"WB2P");
    assert!(
        Wb2Bundle::parse(&bundle_form(&banks))
            .unwrap_err()
            .contains("BANK record 1: expected FORM/WB2K")
    );

    let mut records = vec![preset(0); 5];
    records[2][20..24].copy_from_slice(&2u32.to_be_bytes());
    assert!(
        Wb2Bank::parse(&bank_form(HEAD, &records))
            .unwrap_err()
            .contains("PRST record 3: unsupported WB2P version 2")
    );
    assert!(
        Wb2Bank::parse(&bank_form(&HEAD[..11], &records))
            .unwrap_err()
            .contains("at least 12")
    );
}

#[test]
fn rejects_bad_framing_at_each_nesting_level() {
    let fixture = bundle();
    for len in 0..fixture.len() {
        assert!(Wb2Bundle::parse(&fixture[..len]).is_err(), "prefix {len}");
    }
    // Bundle FORM/HEAD/LIST, first bank FORM/HEAD/LIST, first preset FORM/PINF.
    for offset in [4, 16, 36, 48, 60, 84, 96, 108] {
        let mut malformed = fixture.clone();
        malformed[offset..offset + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Wb2Bundle::parse(&malformed).is_err(), "size at {offset}");
    }

    let concatenated = [&fixture[..], &fixture].concat();
    assert!(
        Wb2Bundle::parse(&concatenated)
            .unwrap_err()
            .contains("expected one")
    );
}

#[test]
fn saves_new_files_and_preserves_existing_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let input = bundle();
    let bundle = Wb2Bundle::parse(&input).unwrap();
    let bank_file = dir.path().join("synthetic.bnk");
    let bundle_file = dir.path().join("synthetic.bun");
    bundle.banks()[0].save_new(&bank_file).unwrap();
    bundle.save_new(&bundle_file).unwrap();
    assert_eq!(std::fs::read(&bank_file).unwrap(), bank(0));
    assert_eq!(std::fs::read(&bundle_file).unwrap(), input);

    for path in [&bank_file, &bundle_file] {
        std::fs::write(path, b"original").unwrap();
    }
    assert!(bundle.banks()[0].save_new(&bank_file).is_err());
    assert!(bundle.save_new(&bundle_file).is_err());
    for path in [&bank_file, &bundle_file] {
        assert_eq!(std::fs::read(path).unwrap(), b"original");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}
