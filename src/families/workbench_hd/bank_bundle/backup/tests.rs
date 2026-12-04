use super::*;

const DECEMBER: LocalCalendar = LocalCalendar {
    year: 2026,
    month: 12,
    day: 3,
    hour: 0,
    minute: 4,
    second: 5,
};

#[test]
fn dated_backup_formats_midnight_noon_and_unpadded_hours() {
    for (hour, clock) in [
        (0, "12.04.05am"),
        (1, "1.04.05am"),
        (12, "12.04.05pm"),
        (23, "11.04.05pm"),
    ] {
        assert_eq!(
            dated_backup_basename(LocalCalendar { hour, ..DECEMBER }, BackupLabel::User).unwrap(),
            format!("User Backup Dec-03-2026 {clock}.bun"),
        );
    }
}

#[test]
fn dated_backup_uses_fixed_english_months_and_the_supplied_local_fields() {
    let expected = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    for (month, expected) in (1..=12).zip(expected) {
        // March 8 at this hour is in the DST gap in some zones. The basename
        // uses the injected fields without a timezone or DST calculation.
        let calendar = LocalCalendar {
            month,
            day: 8,
            hour: 2,
            ..DECEMBER
        };
        assert_eq!(
            dated_backup_basename(calendar, BackupLabel::User).unwrap(),
            format!("User Backup {expected}-08-2026 2.04.05am.bun"),
        );
    }
}

#[test]
fn dated_backup_uses_original_model_aliases_and_fallbacks() {
    let expected = [
        (None, "JTV"),
        (Some(0), "JTV-59"),
        (Some(1), "JTV-69"),
        (Some(2), "JTV-89"),
        (Some(3), "JTV-59"),
        (Some(4), "JTV-89F"),
        (Some(5), "Variax Std"),
        (Some(6), "Shuriken Variax SR270"),
        (Some(7), "Shuriken Variax SR250"),
        (Some(255), "JTV-59"),
    ];
    for (byte, label) in expected {
        let selection = BackupLabel::Model(byte.map(Wb2ModelByte::from_byte));
        assert_eq!(
            dated_backup_basename(DECEMBER, selection).unwrap(),
            format!("{label} Backup Dec-03-2026 12.04.05am.bun"),
        );
    }
}

#[test]
fn dated_backup_checks_local_field_ranges_and_allows_a_leap_second() {
    let leap_day = LocalCalendar {
        year: 2000,
        month: 2,
        day: 29,
        second: 60,
        ..DECEMBER
    };
    assert_eq!(
        dated_backup_basename(leap_day, BackupLabel::User).unwrap(),
        "User Backup Feb-29-2000 12.04.60am.bun",
    );
    for invalid in [
        LocalCalendar {
            year: 1900,
            ..leap_day
        },
        LocalCalendar {
            month: 0,
            ..DECEMBER
        },
        LocalCalendar {
            month: 13,
            ..DECEMBER
        },
        LocalCalendar { day: 0, ..DECEMBER },
        LocalCalendar {
            hour: 24,
            ..DECEMBER
        },
        LocalCalendar {
            minute: 60,
            ..DECEMBER
        },
        LocalCalendar {
            second: 61,
            ..DECEMBER
        },
    ] {
        assert!(dated_backup_basename(invalid, BackupLabel::User).is_err());
    }
}
