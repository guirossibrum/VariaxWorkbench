pub mod current_store;
pub mod edit_buffer;
pub(crate) mod file;
#[doc(hidden)]
pub mod live_actions;
#[doc(hidden)]
pub mod live_drafts;
pub mod patch_transfer;

use line6_devices::family::podxt;

/// Channel text such as `1A` or `32D`.
pub fn parse_channel(text: &str) -> Result<podxt::Location, String> {
    let text = text.trim().to_ascii_uppercase();
    let Some((number, letter)) = text.split_at_checked(text.len().saturating_sub(1)) else {
        return Err("Type a channel such as 1A or 32D.".into());
    };
    let letter = letter.as_bytes().first().copied().unwrap_or(0);
    let number = number.parse::<u16>().ok();
    let index = match (number, letter) {
        (Some(number), b'A'..=b'D') if (1..=32).contains(&number) => {
            (number - 1) * 4 + u16::from(letter - b'A')
        }
        _ => return Err("Type a channel such as 1A or 32D.".into()),
    };
    podxt::Location::new(podxt::BankKind::Tones, index)
        .ok_or_else(|| "Type a channel such as 1A or 32D.".into())
}
