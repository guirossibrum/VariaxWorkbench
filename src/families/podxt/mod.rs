pub mod current_store;
pub mod edit_buffer;
pub(crate) mod file;
pub mod initial_refresh;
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

/// Pair stationary destination rows with dragged objects, whose positions may
/// change when an earlier pair overlaps a later source.
pub(crate) fn swap_librarian_rows<P: Copy + Eq, E>(
    selection: &[P],
    target: P,
    destinations: impl IntoIterator<Item = P>,
    mut swap: impl FnMut(P, P) -> Result<(), E>,
) -> Result<(), E> {
    let mut positions = selection.to_vec();
    let mut failure = None;
    for (index, destination) in destinations.into_iter().take(selection.len()).enumerate() {
        let source = positions[index];
        if selection[index] == target || source == destination {
            continue;
        }
        if let Err(error) = swap(source, destination) {
            failure.get_or_insert(error);
            continue;
        }
        for position in &mut positions[index + 1..] {
            if *position == destination {
                *position = source;
            }
        }
    }
    failure.map_or(Ok(()), Err)
}
