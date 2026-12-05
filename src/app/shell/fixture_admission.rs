//! Internal fake-backed acquisition contract. This is not a native adapter.
use super::super::detection::DeviceKey;
use super::fixture_group::Binding;
use variax_workbench::cli_output::CommandError;

#[derive(Clone)]
pub(crate) struct Bound {
    device: DeviceKey,
    parent: DeviceKey,
    registry_id: Option<u64>,
}

/// Bind a selected fake unit and its exact verified parent before waiting for
/// a rig. A supplied key is not, by itself, native attachment evidence.
pub(crate) fn bind(snapshot: &[Binding], selected: &Binding) -> Result<Bound, CommandError> {
    let device = &selected.key;
    let (path, _) = device
        .attachment
        .usb_location()
        .ok_or_else(|| CommandError::refused("Missing selected route."))?;
    let unit = format!("{}:{path}", device.family_id);
    if !matches!(device.family_id, "podxt" | "variax")
        || selected.unit != unit
        || snapshot
            .iter()
            .filter(|row| row.key == *device && row.unit == selected.unit)
            .count()
            != 1
        || snapshot
            .iter()
            .filter(|row| row.unit == selected.unit)
            .count()
            != 1
        || snapshot.iter().filter(|row| row.key == *device).count() != 1
    {
        return Err(CommandError::refused(
            "Selected fixture binding is stale or ambiguous.",
        ));
    }
    let parent = if device.family_id == "variax" {
        device
            .podxt_upstream()
            .ok_or_else(|| CommandError::refused("Missing linked parent."))?
    } else {
        if device.podxt_upstream().is_some() {
            return Err(CommandError::refused("Invalid PODxt fixture key."));
        }
        device.clone()
    };
    let parent_unit = format!("podxt:{path}");
    if snapshot
        .iter()
        .filter(|row| row.key == parent && row.unit == parent_unit)
        .count()
        != 1
        || snapshot.iter().filter(|row| row.key == parent).count() != 1
        || snapshot
            .iter()
            .filter(|row| row.unit == parent_unit)
            .count()
            != 1
    {
        return Err(CommandError::refused(
            "Selected fixture parent is stale or ambiguous.",
        ));
    }
    Ok(Bound {
        device: device.clone(),
        parent,
        registry_id: device.attachment.usb_registry_id(),
    })
}

fn verify(
    bound: &Bound,
    current: &mut impl FnMut(&DeviceKey) -> bool,
    registry: &mut impl FnMut() -> Option<u64>,
) -> Result<(), CommandError> {
    let Some(expected) = bound.registry_id else {
        return Err(CommandError::refused(
            "No selection-time attachment lifetime proof is available.",
        ));
    };
    if !current(&bound.device) || !current(&bound.parent) || registry() != Some(expected) {
        return Err(CommandError::refused(
            "Selected attachment or linked guitar changed.",
        ));
    }
    Ok(())
}

/// The fake opener must invoke `before_claim` on its opened handle, then finish
/// checked cleanup on every return. Existing checked-link semantics report any
/// cleanup failure separately. No native route is selected by this function.
pub(crate) fn acquire(
    bound: &Bound,
    mut current: impl FnMut(&DeviceKey) -> bool,
    mut registry: impl FnMut() -> Option<u64>,
    wait: impl FnOnce() -> Result<(), CommandError>,
    checked_open: impl FnOnce(&mut dyn FnMut() -> Result<(), CommandError>) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    verify(bound, &mut current, &mut registry)?;
    wait()?;
    verify(bound, &mut current, &mut registry)?;
    let mut checked = false;
    let result = checked_open(&mut || {
        checked = false;
        verify(bound, &mut current, &mut registry)?;
        checked = true;
        Ok(())
    });
    if result.is_ok() && !checked {
        return Err(CommandError::refused(
            "The fake opener omitted the pre-claim check.",
        ));
    }
    result
}
