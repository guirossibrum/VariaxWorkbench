use super::detection::{DeviceDiscovery, DiscoveryProfile};
use super::{ProductFamily, podxt_panel, variax_panel, workbench_hd_panel};

pub(super) const FAMILIES: &[&dyn ProductFamily] = &[
    &variax_panel::FAMILY,
    &podxt_panel::FAMILY,
    &workbench_hd_panel::FAMILY,
];

pub(super) const LEGACY_STARTUP: &dyn ProductFamily = &variax_panel::FAMILY;

pub(super) const DEVICE_PROFILES: &[DiscoveryProfile] = &[
    DiscoveryProfile {
        family: &podxt_panel::FAMILY,
        discovery: DeviceDiscovery::Automatic(variax_workbench::device_probe::PODXT_LIVE_USB),
    },
    DiscoveryProfile {
        family: &variax_panel::FAMILY,
        discovery: DeviceDiscovery::ViaBridge(variax_workbench::device_probe::PODXT_LIVE_USB),
    },
    DiscoveryProfile {
        family: &variax_panel::FAMILY,
        discovery: DeviceDiscovery::Automatic(variax_workbench::device_probe::VARIAX_USB_INTERFACE),
    },
];

#[cfg(test)]
#[test]
fn every_registered_desktop_family_has_a_cli_profile() {
    use std::collections::BTreeSet;
    use variax_workbench::{cli_actions, rig::ProductProfile};

    let profiles: BTreeSet<_> = ProductProfile::ALL
        .iter()
        .map(|profile| cli_actions::family_id(profile.family()))
        .collect();
    let mut editors = BTreeSet::new();
    for family in FAMILIES {
        let id = family.info().id;
        assert!(profiles.contains(id), "missing CLI profile for editor {id}");
        assert!(editors.insert(id), "duplicate editor family {id}");
    }
    for profile in DEVICE_PROFILES {
        let id = profile.family.info().id;
        assert!(
            editors.contains(id),
            "missing CLI profile for discovery family {id}"
        );
    }
}

#[cfg(test)]
#[test]
fn workbench_hd_replaces_hd500x_without_registering_a_discovery_route() {
    let ids: Vec<_> = FAMILIES.iter().map(|family| family.info().id).collect();
    assert_eq!(ids, ["variax", "podxt", "workbench-hd"]);
    assert!(
        DEVICE_PROFILES
            .iter()
            .all(|profile| !matches!(profile.family.info().id, "hd500x" | "workbench-hd"))
    );
}
