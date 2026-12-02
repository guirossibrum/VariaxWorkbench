use super::Wb2ModelByte;

// Synthetic model bytes and the expected host labels from the #507 matrix.
#[test]
fn device_info_applies_the_model_label_to_the_product_name() {
    let fixtures = [
        (0, "James Tyler Variax (JTV-59)"),
        (1, "James Tyler Variax (JTV-69)"),
        (2, "James Tyler Variax (JTV-89)"),
        (3, "James Tyler Variax (JTV-59)"),
        (4, "James Tyler Variax (JTV-89F)"),
        (5, "Variax Standard"),
        (6, "Shuriken Variax SR270"),
        (7, "Shuriken Variax SR250"),
        (u8::MAX, "James Tyler Variax (JTV-59)"),
    ];
    for (byte, expected) in fixtures {
        let model = Wb2ModelByte::from_byte(byte);
        assert_eq!(model.as_byte(), byte);
        assert_eq!(
            model.device_info_label().apply("James Tyler Variax"),
            expected,
            "model byte {byte}"
        );
    }
}

#[test]
fn dated_backup_uses_the_model_label_from_the_host_backup_table() {
    let expected = [
        "JTV-59",
        "JTV-69",
        "JTV-89",
        "JTV-59",
        "JTV-89F",
        "Variax Std",
        "Shuriken Variax SR270",
        "Shuriken Variax SR250",
    ];
    for (byte, label) in (0..=7).zip(expected) {
        assert_eq!(Wb2ModelByte::from_byte(byte).backup_model_label(), label);
    }
}

#[test]
fn knob_name_fixtures_use_all_eleven_editor_rows_in_order() {
    let fixtures: &[(&[u8], &str)] = &[
        (
            &[0, 1, 3, 5],
            "STANDARD|DROP D|1/2 DOWN|DROP Db|1 DOWN|DADGAD|OPEN D|BLUES G|RESO G|OPEN A|BARITONE",
        ),
        (
            &[2, 4],
            "STANDARD|DROP D|1/2 DOWN|DROP Db|1 DOWN|DROP C|m3 DOWN|DROP B|M3 DOWN|DROP Bb|BARITONE",
        ),
        (
            &[6, 7],
            "STANDARD|USER I|USER II|USER III|USER IV|1 DOWN|2 DOWN|DROP C|BARITONE|DROP A|OCTAVE",
        ),
    ];
    for &(bytes, expected) in fixtures {
        for &byte in bytes {
            let names = Wb2ModelByte::from_byte(byte).knob_names();
            assert_eq!(names.join("|"), expected, "model byte {byte}");
            assert_eq!(names.get(11), None);
        }
    }
}

#[test]
fn bank_name_fixtures_use_all_twelve_editor_banks_in_order() {
    let fixtures: &[(&[u8], &str)] = &[
        (
            &[0, 1, 2, 3, 4, 5],
            "Custom 1|T-Model|Spank|Lester|Special|R-Billy|Chime|Semi|Jazzbox|Acoustic|Reso|Custom 2",
        ),
        (
            &[6, 7],
            "User I|User II|User III|User IV|Shuriken|T-Model|Spank|Lester|Acoustic|Jazz|World|Twang",
        ),
    ];
    for &(bytes, expected) in fixtures {
        for &byte in bytes {
            let names = Wb2ModelByte::from_byte(byte).bank_names();
            assert_eq!(names.join("|"), expected, "model byte {byte}");
            assert_eq!(names.get(12), None);
        }
    }
}

#[test]
fn unlisted_bytes_preserve_the_input_and_use_the_host_fallback() {
    let fallback = Wb2ModelByte::from_byte(0);
    for byte in 8..=u8::MAX {
        let model = Wb2ModelByte::from_byte(byte);
        assert_eq!(model.as_byte(), byte);
        assert_eq!(model.device_info_label(), fallback.device_info_label());
        assert_eq!(model.knob_names(), fallback.knob_names());
        assert_eq!(model.bank_names(), fallback.bank_names());
        assert_eq!(model.backup_model_label(), fallback.backup_model_label());
    }
}
