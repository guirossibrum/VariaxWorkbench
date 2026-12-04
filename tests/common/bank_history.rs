//! Historical structural fixture shared by the parser and bundle matrix tests.

fn chunk(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_vec();
    bytes.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    bytes.extend_from_slice(payload);
    if !payload.len().is_multiple_of(2) {
        bytes.push(0);
    }
    bytes
}

pub fn example_with_patch_kind(kind: [u8; 4]) -> Vec<u8> {
    let mut info = vec![0; 68];
    info[4..6].copy_from_slice(&('B' as u16).to_be_bytes());
    let mut bank = b"BANK".to_vec();
    bank.extend(chunk(b"BINF", &info));
    let mut preset = include_bytes!("../fixtures/editor-preset.vwm").to_vec();
    preset[8..12].copy_from_slice(&kind);
    bank.extend_from_slice(&preset);
    let mut bundle = b"L6BA".to_vec();
    bundle.extend(chunk(b"HEAD", &1u32.to_be_bytes()));
    bundle.extend(chunk(b"LIST", &bank));
    chunk(b"FORM", &bundle)
}

pub fn rejected_inputs() -> impl Iterator<Item = Vec<u8>> {
    let bytes = example_with_patch_kind(*b"L6PA");
    let mut invalid = bytes.clone();
    invalid[28..32].copy_from_slice(&u32::MAX.to_be_bytes());
    (0..bytes.len())
        .map(move |end| bytes[..end].to_vec())
        .chain([invalid])
}

pub const WORKBENCH_PATCH_FORMS: [[u8; 4]; 3] = [*b"L6PA", *b"L6FS", *b"L6AS"];
pub const SINGLE_SLOT_EDIT: &str = "Changed";
pub const FORM_ROUNDTRIP_NAME: &str = "POD copy";
pub const FIXED_BANK_RENAME_INDEX: usize = 1;
pub const FIXED_BANK_REJECTED_NAMES: [&str; 5] = [
    "1234567890123456789",
    "démo",
    "line\nbreak",
    "tab\t",
    "\u{7f}",
];
pub const FIXED_BANK_ACCEPTED_NAME: &str = "123456789012345678";
pub const RESIZE_BANK_INDEX: usize = 1;

pub fn two_slot_replacements(bundle: &super::BundleFile) -> [super::PresetFile; 2] {
    let source = &bundle.banks()[RESIZE_BANK_INDEX];
    let mut first = source.presets()[1].clone();
    first
        .set_metadata(super::PresetText::Notes, "A larger first model")
        .unwrap();
    let mut second = source.presets()[0].clone();
    second
        .set_metadata(super::PresetText::Notes, "A larger second model, too")
        .unwrap();
    [first, second]
}
