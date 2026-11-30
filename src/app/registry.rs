use super::detection::{DeviceDiscovery, DiscoveryProfile};
use super::{ProductFamily, hd500x_panel, podxt_panel, variax_panel};

pub(super) const FAMILIES: &[&dyn ProductFamily] = &[
    &variax_panel::FAMILY,
    &podxt_panel::FAMILY,
    &hd500x_panel::FAMILY,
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
    DiscoveryProfile {
        family: &hd500x_panel::FAMILY,
        discovery: DeviceDiscovery::Manual((
            variax_workbench::pod_hd500x::USB_VENDOR_ID,
            variax_workbench::pod_hd500x::USB_PRODUCT_ID,
        )),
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
