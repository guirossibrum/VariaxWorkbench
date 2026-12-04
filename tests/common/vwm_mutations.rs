//! Historical input generator for the shared malformed file smoke test.

pub const SEED: u64 = 0x600;

pub fn mutated_inputs() -> impl Iterator<Item = Vec<u8>> {
    let fixture = include_bytes!("../fixtures/editor-preset.vwm");
    let mut state = SEED;
    (0..4096).map(move |index| {
        let mut bytes = if index % 2 == 0 {
            fixture.to_vec()
        } else {
            vec![0; index % 1024]
        };
        for _ in 0..8 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            if !bytes.is_empty() {
                let offset = state as usize % bytes.len();
                bytes[offset] = (state >> 32) as u8;
            }
        }
        bytes
    })
}
