//! Offline model-pack decisions traced to Line 6 Edit 3.06.
//! See `docs/reference/pod-model-selection-contract.md` for provenance.

/// Returns the original editor's required pack bit, or zero for default-true IDs.
/// This is an eligibility check, not evidence that a pack is installed.
pub fn podxt_model_pack(model: u32) -> u8 {
    match model {
        0x00020009 | 0x0002000d | 0x00020025 | 0x0002002f | 0x00020031 | 0x00020035
        | 0x00020037 | 0x00020038 | 0x00020039 | 0x0002003a | 0x0002003e | 0x00020040
        | 0x00020041 | 0x00020045 | 0x00020046 | 0x00020047 | 0x00020048 | 0x00020049 => 1,
        0x00020002 | 0x00020003 | 0x00020004 | 0x0002000b | 0x00020016 | 0x00020017
        | 0x0002001c | 0x0002001f | 0x00020028 | 0x0002002b | 0x00020030 | 0x00020033
        | 0x00020034 | 0x00020036 | 0x0002003f | 0x00020042 | 0x00020043 | 0x00020044 => 2,
        0x02000003 | 0x02000006 | 0x0202000b | 0x0202000c | 0x0202000d | 0x0202000e
        | 0x0202000f | 0x02030011 | 0x02030012 | 0x02030013 | 0x02030014 | 0x02030015
        | 0x02030017 | 0x02030018 | 0x02030019 | 0x0203001a | 0x0203001b | 0x0203001c
        | 0x0203001e | 0x0203001f | 0x02050001 | 0x02050006 | 0x02050007 | 0x020a0001
        | 0x020a0002 | 0x020a0003 | 0x020a0004 | 0x020a0005 | 0x020a0006 | 0x020a0007
        | 0x020a0008 | 0x020a0009 | 0x020a000a | 0x020a000b | 0x020a000c => 4,
        0x00030001 | 0x00030002 | 0x00030003 | 0x00030004 | 0x00030005 | 0x00030006
        | 0x00030007 | 0x00030008 | 0x00030009 | 0x0003000a | 0x0003000b | 0x0003000c
        | 0x0003000d | 0x0003000e | 0x0003000f | 0x00030010 | 0x00030011 | 0x00030012
        | 0x00030013 | 0x00030014 | 0x00030015 | 0x00030016 | 0x00030017 | 0x00030018
        | 0x00030019 | 0x0003001a | 0x0003001b | 0x0003001c | 0x01030001 | 0x01030002
        | 0x01030003 | 0x01030004 | 0x01030005 | 0x01030006 | 0x01030007 | 0x01030008
        | 0x01030009 | 0x0103000a | 0x0103000b | 0x0103000c | 0x0103000d | 0x0103000e
        | 0x0103000f | 0x01030010 | 0x01030011 | 0x01030012 | 0x01030013 | 0x01030014
        | 0x01030015 | 0x01030016 => 8,
        _ => 0,
    }
}

/// Match L6SharcToneEditor.IsModelInstalled for a PODxt device using an
/// already-known installed-pack mask. Other device families default to true.
pub fn podxt_model_is_installed(model: u32, packs: u8) -> bool {
    let required = podxt_model_pack(model);
    required == 0 || packs & required != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pod_preset::pod_parameter_table;

    #[test]
    fn source_pack_groups_and_default_true_follow_each_mask() {
        for (id, bit) in [
            (131081, 1),
            (131074, 2),
            (0x0205_0006, 4),
            (0x0103_0016, 8),
            (0x7fff_ffff, 0),
        ] {
            assert_eq!(podxt_model_pack(id), bit);
            for mask in 0..16 {
                assert_eq!(
                    podxt_model_is_installed(id, mask),
                    bit == 0 || mask & bit != 0
                );
            }
        }
        assert_eq!(
            (0..=0x0003_0020)
                .filter(|&id| podxt_model_pack(id) == 1)
                .count(),
            18
        );
        assert_eq!(
            (0..=0x0003_0020)
                .filter(|&id| podxt_model_pack(id) == 2)
                .count(),
            18
        );
        for model in &pod_parameter_table().catalog {
            assert_eq!(
                podxt_model_pack(model.id),
                model.pack,
                "{} {:#x}",
                model.block,
                model.id
            );
        }
    }
}
