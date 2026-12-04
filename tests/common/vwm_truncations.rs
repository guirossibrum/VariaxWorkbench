//! Historical synthetic input generator shared with the VWM coverage manifest.

pub fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut output = id.to_vec();
    output.extend_from_slice(&(data.len() as u32).to_be_bytes());
    output.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        output.push(0xa5);
    }
    output
}

pub fn example() -> Vec<u8> {
    let mut info = vec![0; 76];
    info[..4].copy_from_slice(&1u32.to_be_bytes());
    info[4..8].copy_from_slice(&0x70004u32.to_be_bytes());
    info[8..10].copy_from_slice(&('A' as u16).to_be_bytes());
    let mut minfo = vec![];
    minfo.extend_from_slice(&0x03110004u32.to_be_bytes());
    minfo.extend_from_slice(&0x02010001u32.to_be_bytes());
    minfo.extend_from_slice(&[0, 0, 0, 1]);
    let mut param = vec![];
    for value in [0x3f200000u32, 1, 2.5f32.to_bits()] {
        param.extend_from_slice(&value.to_be_bytes());
    }
    let mut model = b"MODL".to_vec();
    model.extend(chunk(b"MINF", &minfo));
    model.extend(chunk(b"PARM", &param));
    let mut patch = b"PATC".to_vec();
    patch.extend(chunk(b"LIST", &model));
    let mut data = b"L6PA".to_vec();
    data.extend(chunk(b"PINF", &info));
    data.extend(chunk(b"JUNK", &[9, 8, 7]));
    data.extend(chunk(b"LIST", &patch));
    chunk(b"FORM", &data)
}

pub fn rejected_inputs() -> Vec<Vec<u8>> {
    let source = example();
    let mut cases = Vec::new();
    for end in 0..source.len() {
        cases.push(source[..end].to_vec());
        if end >= 12 {
            // Keep the inner declarations and repair only the outer length.
            let mut truncated = source[..end].to_vec();
            truncated[4..8].copy_from_slice(&((end - 8) as u32).to_be_bytes());
            cases.push(truncated);
        }
    }
    let mut broken = source;
    broken[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
    cases.push(broken);
    cases
}
