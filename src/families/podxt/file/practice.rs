/// Built-in offline examples for the Practice menu. Both are the same
/// synthetic documents the existing GUI tests already build.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PracticeTone {
    AmpAndEffects,
    StompboxCollection,
}

impl PracticeTone {
    pub const ALL: [PracticeTone; 2] = [
        PracticeTone::AmpAndEffects,
        PracticeTone::StompboxCollection,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::AmpAndEffects => "amp-effects",
            Self::StompboxCollection => "stompbox-collection",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            PracticeTone::AmpAndEffects => "Amp and Effects Tone",
            PracticeTone::StompboxCollection => "Stompbox Collection",
        }
    }

    pub fn bytes(self) -> Vec<u8> {
        match self {
            PracticeTone::AmpAndEffects => sample_amp_effects_tone(b"L6PA"),
            PracticeTone::StompboxCollection => {
                let tone = sample_stomp_model_tone(0x0205_0006);
                sample_pod_bundle(std::slice::from_ref(&tone))
            }
        }
    }
}

pub fn sample_amp_effects_tone(container: &[u8; 4]) -> Vec<u8> {
    fn parameter(id: u32, value: f32) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&((0x3fu32 << 24) | id).to_be_bytes());
        data.extend_from_slice(&1u32.to_be_bytes());
        data.extend_from_slice(&value.to_bits().to_be_bytes());
        chunk(b"PARM", &data)
    }
    fn model(slot: u32, model_id: u32, parameters: &[Vec<u8>]) -> Vec<u8> {
        let mut minf = Vec::new();
        minf.extend_from_slice(&model_id.to_be_bytes());
        minf.extend_from_slice(&slot.to_be_bytes());
        minf.extend_from_slice(&[0, 0, 0, 1]);
        let mut body = b"MODL".to_vec();
        body.extend(chunk(b"MINF", &minf));
        for parameter in parameters {
            body.extend_from_slice(parameter);
        }
        body.extend(chunk(b"XTRA", &[0xde, 0xad, 0xbe]));
        chunk(b"LIST", &body)
    }

    let mut info = vec![0; 76];
    info[..4].copy_from_slice(&1u32.to_be_bytes());
    info[4..8].copy_from_slice(&super::PODXT_LIVE_TONE_ID.to_be_bytes());
    info[8..10].copy_from_slice(&u16::from(b'A').to_be_bytes());
    info[72..76].copy_from_slice(&super::PODXT_LIVE_HOST_MIN_VERSION.to_be_bytes());
    let mut patch = b"PATC".to_vec();
    patch.extend(model(
        super::AMP_SLOT,
        super::PLEXI_45_MODEL,
        &[parameter(super::AMP_DRIVE_PARAM, 0.5)],
    ));
    patch.extend(model(
        super::STOMP_SLOT,
        super::STOMP_DRIVE_MODEL_ID,
        &[
            parameter(super::STOMP_DRIVE_PARAM, 0.25),
            parameter(super::STOMP_GAIN_PARAM, 0.5),
            parameter(super::STOMP_TONE_PARAM, 0.75),
        ],
    ));
    patch.extend(model(
        super::MOD_SLOT,
        super::MOD_CONTROL_MODEL_IDS[0],
        &[
            parameter(0x0010_0001, 0.2),
            parameter(0x0010_0002, 0.4),
            parameter(0x0010_0003, 0.6),
        ],
    ));
    patch.extend(model(
        super::REVERB_SLOT,
        super::REVERB_CONTROL_MODEL_IDS[0],
        &[parameter(0x0010_0000, 0.3), parameter(0x0010_0002, 0.6)],
    ));
    patch.extend(model(
        super::DELAY_SLOT,
        super::DELAY_CONTROL_MODEL_IDS[0],
        &[
            parameter(0x0010_0001, 0.2),
            parameter(0x0010_0002, 0.4),
            parameter(0x0010_0003, 0.6),
        ],
    ));
    let mut data = container.to_vec();
    data.extend(chunk(b"ODD!", &[0x17, 0x28, 0x39]));
    data.extend(chunk(b"PINF", &info));
    data.extend(chunk(b"LIST", &patch));
    chunk(b"FORM", &data)
}

pub fn sample_stomp_model_tone(model_id: u32) -> Vec<u8> {
    let mut info = vec![0; 80];
    info[..4].copy_from_slice(&1u32.to_be_bytes());
    info[4..8].copy_from_slice(&super::PODXT_LIVE_TONE_ID.to_be_bytes());
    info[8..10].copy_from_slice(&u16::from(b'S').to_be_bytes());
    info[72..76].copy_from_slice(&super::PODXT_LIVE_HOST_MIN_VERSION.to_be_bytes());
    let mut minf = Vec::new();
    minf.extend_from_slice(&model_id.to_be_bytes());
    minf.extend_from_slice(&super::STOMP_SLOT.to_be_bytes());
    minf.extend_from_slice(&[0xfe, 0x12, 0x34, 0x01]);
    let mut model = b"MODL".to_vec();
    model.extend(chunk(b"MINF", &minf));
    model.extend(chunk(b"PARM", &[0xde, 0xad, 0xbe]));
    model.extend(chunk(b"XTRA", &[0x55, 0x66]));
    let mut patch = b"PATC".to_vec();
    patch.extend(chunk(b"LIST", &model));
    let mut data = b"L6PA".to_vec();
    data.extend(chunk(b"PINF", &info));
    data.extend(chunk(b"LIST", &patch));
    chunk(b"FORM", &data)
}

pub fn sample_pod_bundle(tones: &[Vec<u8>]) -> Vec<u8> {
    let mut root = b"L6CO".to_vec();
    root.extend(chunk(b"JUNK", &[0x71, 0x72, 0x73]));
    for (index, tone) in tones.iter().enumerate() {
        let mut bank = if index == 0 {
            b"BANK".to_vec()
        } else {
            b"FLDR".to_vec()
        };
        let mut info = vec![0; 68];
        info[4..6].copy_from_slice(&u16::from(b'A' + index as u8).to_be_bytes());
        bank.extend(chunk(b"BINF", &info));
        bank.extend(chunk(b"NOTE", &[0x91, 0x92, 0x93]));
        bank.extend_from_slice(tone);
        root.extend(chunk(b"LIST", &bank));
    }
    chunk(b"FORM", &root)
}

fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut output = id.to_vec();
    output.extend_from_slice(&(data.len() as u32).to_be_bytes());
    output.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        output.push(0xa5);
    }
    output
}
