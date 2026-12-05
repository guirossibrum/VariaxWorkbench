//! Fixed-snapshot fixture coordinator. No native discovery or CLI wiring.
use super::super::detection::{AttachmentKey, DeviceKey};
use std::collections::BTreeSet;
use variax_workbench::{
    cli_device::{DownloadOutcome, Downloads},
    cli_output::{CommandError, ResourceState},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Decision {
    Read,
    Skip,
    Cancel,
}

#[derive(Clone)]
pub(crate) struct Binding {
    pub key: DeviceKey,
    pub unit: String,
}

pub(crate) struct Member {
    pub binding: Binding,
    pub decision: Decision,
}

pub(crate) struct Execution {
    pub result: Result<DownloadOutcome, CommandError>,
    /// Set only for an invocation-wide interrupt after checked cleanup returns.
    pub interrupted: bool,
}

pub(crate) enum Item {
    Executed(Execution),
    OpenFailed,
    Stale,
    Blocked,
    Interrupted,
}

pub(crate) struct Outcome<T> {
    pub first_opened: Option<T>,
    pub items: Vec<Item>,
}

/// The snapshot and the key-to-unit bindings are explicitly supplied verified
/// fakes. A real CLI discovery adapter must not treat this as native identity.
pub(crate) fn run<T>(
    downloads: &mut Downloads,
    snapshot: &[Binding],
    members: &[Member],
    mut current: impl FnMut(&DeviceKey) -> bool,
    mut open: impl FnMut(&DeviceKey) -> Option<T>,
    mut execute: impl FnMut(&mut Downloads, &Member) -> Execution,
) -> Result<Outcome<T>, String> {
    let mut unique = BTreeSet::new();
    let mut previous_index = None;
    for member in members {
        let key = &member.binding.key;
        let Some((path, _)) = key.attachment.usb_location() else {
            return Err("Missing fake route.".into());
        };
        let expected = format!("{}:{path}", key.family_id);
        let exact = snapshot
            .iter()
            .filter(|entry| entry.key == *key && entry.unit == member.binding.unit)
            .count()
            == 1
            && snapshot.iter().filter(|entry| entry.key == *key).count() == 1
            && snapshot
                .iter()
                .filter(|entry| entry.unit == member.binding.unit)
                .count()
                == 1;
        if !matches!(key.family_id, "podxt" | "variax")
            || (key.family_id == "podxt" && key.podxt_upstream().is_some())
            || member.binding.unit != expected
            || !exact
            || !unique.insert(key.clone())
            || !current(key)
        {
            return Err("Stale, unbound or duplicate fixture member.".into());
        }
        let index = snapshot
            .iter()
            .position(|entry| entry.key == *key)
            .expect("exact binding was checked");
        if previous_index.is_some_and(|previous| index <= previous) {
            return Err("Fixture members are not in snapshot order.".into());
        }
        previous_index = Some(index);
        if key.family_id == "variax" {
            let Some(parent) = key.podxt_upstream() else {
                return Err("Fixture guitar has no verified parent.".into());
            };
            if snapshot.iter().filter(|entry| entry.key == parent).count() != 1 || !current(&parent)
            {
                return Err("Fixture guitar has no current verified parent.".into());
            }
        }
    }
    let mut first_opened = None;
    let mut items = Vec::with_capacity(members.len());
    let mut blocked = BTreeSet::<AttachmentKey>::new();
    let mut interrupted = false;
    for member in members {
        let key = &member.binding.key;
        if interrupted {
            items.push(Item::Interrupted);
            continue;
        }
        if !current(key) || key.podxt_upstream().is_some_and(|parent| !current(&parent)) {
            items.push(Item::Stale);
            continue;
        }
        if matches!(member.decision, Decision::Skip | Decision::Cancel) {
            let result = execute(downloads, member);
            interrupted = result.interrupted;
            items.push(Item::Executed(result));
            continue;
        }
        if blocked.contains(&key.attachment) {
            items.push(Item::Blocked);
            continue;
        }
        let Some(tab) = open(key) else {
            items.push(Item::OpenFailed);
            continue;
        };
        if first_opened.is_none() {
            first_opened = Some(tab);
        }
        let result = execute(downloads, member);
        let uncertain =
            match &result.result {
                Err(error) => error.resource_state() == ResourceState::RequiresVerification,
                Ok(outcome) => outcome.startup.as_ref().err().is_some_and(|error| {
                    error.resource_state() == ResourceState::RequiresVerification
                }),
            };
        if uncertain {
            blocked.insert(key.attachment.clone());
        }
        interrupted = result.interrupted;
        items.push(Item::Executed(result));
    }
    Ok(Outcome {
        first_opened,
        items,
    })
}
