use super::super::model::Wb2ModelByte;

const MONTHS: [(&str, u8); 12] = [
    ("Jan", 31),
    ("Feb", 28),
    ("Mar", 31),
    ("Apr", 30),
    ("May", 31),
    ("Jun", 30),
    ("Jul", 31),
    ("Aug", 31),
    ("Sep", 30),
    ("Oct", 31),
    ("Nov", 30),
    ("Dec", 31),
];

/// Calendar fields supplied after the caller has resolved the local timezone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalCalendar {
    pub year: i32,
    /// January is 1.
    pub month: u8,
    pub day: u8,
    /// Hour on the 24-hour clock.
    pub hour: u8,
    pub minute: u8,
    /// Allows 60 for a leap second.
    pub second: u8,
}

/// The original backup flag and, when selected, the current guitar's model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupLabel {
    User,
    /// `None` represents a missing guitar ID.
    Model(Option<Wb2ModelByte>),
}

/// Format an H27 basename using the statically verified Workbench HD 2.15
/// macOS rules. The caller supplies local calendar fields and owns publication.
pub fn dated_backup_basename(
    calendar: LocalCalendar,
    label: BackupLabel,
) -> Result<String, &'static str> {
    let LocalCalendar {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = calendar;
    let &(month_name, days) = month
        .checked_sub(1)
        .and_then(|index| MONTHS.get(usize::from(index)))
        .ok_or("Workbench HD backup month must be in 1–12.")?;
    let year_magnitude = year.unsigned_abs();
    let leap_february = month == 2
        && year_magnitude.is_multiple_of(4)
        && (!year_magnitude.is_multiple_of(100) || year_magnitude.is_multiple_of(400));
    if !(1..=days + u8::from(leap_february)).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return Err("Invalid local calendar fields for a Workbench HD backup.");
    }

    let label = match label {
        BackupLabel::User => "User",
        BackupLabel::Model(None) => "JTV",
        BackupLabel::Model(Some(model)) => model.backup_model_label(),
    };
    let period = if hour < 12 { "am" } else { "pm" };
    let hour = (hour + 11) % 12 + 1;
    Ok(format!(
        "{label} Backup {month_name}-{day:02}-{year} {hour}.{minute:02}.{second:02}{period}.bun"
    ))
}

#[cfg(test)]
mod tests;
