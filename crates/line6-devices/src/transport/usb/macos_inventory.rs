//! Device-level observations. Registry presence establishes neither a usable
//! configuration nor access to a USB interface.

use super::macos::{Attachment, passive_readiness_message};
#[cfg(any(test, all(target_os = "macos", not(feature = "test-support"))))]
use super::{attachment_path, macos::PODXT_MIDI};
use crate::device_lock::DeviceLock;
use macos_usb_inventory::PublishedInterfaces;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservedPodxt {
    pub registry_id: u64,
    pub location_id: Option<u32>,
    pub address: Option<u8>,
    pub(super) interfaces: PublishedInterfaces,
    pub(super) configuration: Option<u8>,
    route: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassiveReadinessBlock {
    MissingCoordinates { address: bool, route: bool },
    Ambiguous { matches: usize },
    UnreadableChildren { seen: [bool; 2] },
    UnreadableInterfaceNumber { seen: [bool; 2] },
    MissingInterfaces { seen: [bool; 2] },
}

/// Assess a row from the raw scan, before assigning display keys.
pub fn assess_candidate(
    inventory: &[ObservedPodxt],
    index: usize,
) -> Result<Attachment, PassiveReadinessBlock> {
    let attachment = exact_coordinates(inventory, index)?;
    let current = &inventory[index];
    match current.interfaces {
        // Preserve positive eligibility even if other children were unreadable.
        PublishedInterfaces::Read {
            seen: [true, true], ..
        }
        | PublishedInterfaces::IncompleteChildren { seen: [true, true] } => Ok(attachment),
        PublishedInterfaces::IncompleteChildren { seen } => {
            Err(PassiveReadinessBlock::UnreadableChildren { seen })
        }
        PublishedInterfaces::Read {
            seen,
            unknown_number: true,
        } => Err(PassiveReadinessBlock::UnreadableInterfaceNumber { seen }),
        PublishedInterfaces::Read {
            seen,
            unknown_number: false,
        } => Err(PassiveReadinessBlock::MissingInterfaces { seen }),
    }
}

/// Select a route for an identity attempt, including an unconfigured
/// attachment eligible for the locked macOS activation preflight.
pub fn connection_candidate(
    inventory: &[ObservedPodxt],
    index: usize,
) -> Result<Attachment, PassiveReadinessBlock> {
    match assess_candidate(inventory, index) {
        Err(PassiveReadinessBlock::MissingInterfaces {
            seen: [false, false],
        }) if matches!(inventory[index].configuration, None | Some(0)) => {
            exact_coordinates(inventory, index)
        }
        Err(PassiveReadinessBlock::MissingInterfaces { .. })
            if inventory[index].configuration == Some(1) =>
        {
            exact_coordinates(inventory, index)
        }
        result => result,
    }
}

fn exact_coordinates(
    inventory: &[ObservedPodxt],
    index: usize,
) -> Result<Attachment, PassiveReadinessBlock> {
    let current = &inventory[index];
    let (Some(path), Some(address)) = (current.route.as_ref(), current.address) else {
        return Err(PassiveReadinessBlock::MissingCoordinates {
            address: current.address.is_none(),
            route: current.route.is_none(),
        });
    };
    let matches = inventory
        .iter()
        .filter(|record| {
            record.location_id == current.location_id || record.route.as_ref() == Some(path)
        })
        .count();
    if matches != 1 {
        return Err(PassiveReadinessBlock::Ambiguous { matches });
    }
    Ok(Attachment {
        path: path.clone(),
        address,
    })
}

impl ObservedPodxt {
    /// Display label when a portable bus/port route is unavailable.
    pub fn label(&self) -> String {
        match self.location_id {
            Some(location) => format!("USB location {location:08x}"),
            None => "USB location unavailable".into(),
        }
    }

    pub fn route(&self) -> Option<&str> {
        self.route.as_deref()
    }

    pub fn matches_generation(&self, other: &Self) -> bool {
        self.registry_id == other.registry_id
            && self.location_id == other.location_id
            && self.address == other.address
            && self.route == other.route
    }

    /// A candidate for the existing exact libusb opener. This is not
    /// confirmation that its active descriptor or ownership checks will pass.
    pub fn attachment(&self, inventory: &[Self]) -> Option<Attachment> {
        assess_candidate(inventory, self.generation_index(inventory)?).ok()
    }

    fn generation_index(&self, inventory: &[Self]) -> Option<usize> {
        inventory
            .iter()
            .position(|record| record.matches_generation(self))
    }
}

#[cfg(any(test, all(target_os = "macos", not(feature = "test-support"))))]
struct Record {
    vendor: u16,
    product: u16,
    registry_id: u64,
    location_id: Option<u32>,
    address: Option<u8>,
    ports: Vec<u8>,
    configuration: Option<u8>,
    interfaces: PublishedInterfaces,
}

#[cfg(any(test, all(target_os = "macos", not(feature = "test-support"))))]
impl Record {
    fn podxt(self) -> Option<ObservedPodxt> {
        if (self.vendor, self.product) != (PODXT_MIDI.vendor, PODXT_MIDI.product) {
            return None;
        }
        let route = self
            .location_id
            .filter(|_| !self.ports.is_empty())
            .map(|location| attachment_path((location >> 24) as u8, &self.ports));
        Some(ObservedPodxt {
            registry_id: self.registry_id,
            location_id: self.location_id,
            address: self.address,
            interfaces: self.interfaces,
            configuration: self.configuration,
            route,
        })
    }
}

pub fn inventory() -> Result<Vec<ObservedPodxt>, String> {
    #[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
    {
        macos_usb_inventory::records(PODXT_MIDI.vendor, PODXT_MIDI.product).map(|records| {
            records
                .into_iter()
                .filter_map(|record| {
                    Record {
                        vendor: PODXT_MIDI.vendor,
                        product: PODXT_MIDI.product,
                        registry_id: record.registry_id,
                        location_id: record.location_id,
                        address: record.address,
                        ports: record.ports,
                        configuration: record.configuration,
                        interfaces: record.interfaces,
                    }
                    .podxt()
                })
                .collect()
        })
    }
    #[cfg(not(all(target_os = "macos", not(any(test, feature = "test-support")))))]
    {
        Err("Passive Mac USB inventory is unavailable in this build.".into())
    }
}

/// Passive vendor-wide registry observations; never opens a device.
#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
pub fn vendor_inventory() -> Result<
    (
        Vec<ObservedPodxt>,
        Vec<super::variax_interface::Attachment>,
        Vec<(u64, u16)>,
    ),
    String,
> {
    let records = macos_usb_inventory::vendor_records(0x0e41)?
        .into_iter()
        .map(|record| Record {
            vendor: 0x0e41,
            product: record.product_id,
            registry_id: record.registry_id,
            location_id: record.location_id,
            address: record.address,
            ports: record.ports,
            configuration: record.configuration,
            interfaces: record.interfaces,
        });
    Ok(split_vendor_records(records))
}

#[cfg(any(test, all(target_os = "macos", not(feature = "test-support"))))]
fn split_vendor_records(
    records: impl IntoIterator<Item = Record>,
) -> (
    Vec<ObservedPodxt>,
    Vec<super::variax_interface::Attachment>,
    Vec<(u64, u16)>,
) {
    let (mut pods, mut direct, mut other) = (Vec::new(), Vec::new(), Vec::new());
    for record in records {
        if record.vendor != 0x0e41 {
            continue;
        }
        if record.product == 0x4650 {
            if let Some(pod) = record.podxt() {
                pods.push(pod);
            }
        } else if record.product == 0x534d {
            if let (Some(location), Some(address)) = (record.location_id, record.address)
                && !record.ports.is_empty()
            {
                direct.push(super::variax_interface::Attachment {
                    path: attachment_path((location >> 24) as u8, &record.ports),
                    address,
                    registry_id: Some(record.registry_id),
                });
            } else {
                other.push((record.registry_id, record.product));
            }
        } else {
            other.push((record.registry_id, record.product));
        }
    }
    (pods, direct, other)
}

#[cfg(test)]
#[test]
fn vendor_scan_keeps_unknowns_out_of_the_admitted_routes() {
    let row = |vendor, product, registry_id| Record {
        vendor,
        product,
        registry_id,
        location_id: Some(0x01000000),
        address: Some(2),
        ports: vec![3],
        configuration: Some(1),
        interfaces: PublishedInterfaces::Read {
            seen: [true, true],
            unknown_number: false,
        },
    };
    let (pods, direct, other) = split_vendor_records([
        row(0x0e41, 0x4650, 1),
        row(0x0e41, 0x534d, 2),
        row(0x0e41, 0x4152, 3),
        row(0x0e41, 0xffff, 4),
        row(0x1234, 0x4650, 5),
    ]);
    assert_eq!(pods.len(), 1);
    assert_eq!(direct.len(), 1);
    assert_eq!(direct[0].path, "1-3");
    assert_eq!(other, [(3, 0x4152), (4, 0xffff)]);
}

#[cfg(all(target_os = "macos", any(test, feature = "test-support")))]
pub fn vendor_inventory() -> Result<
    (
        Vec<ObservedPodxt>,
        Vec<super::variax_interface::Attachment>,
        Vec<(u64, u16)>,
    ),
    String,
> {
    Err("Passive Mac USB inventory is unavailable in this build.".into())
}

/// Recheck the passive generation immediately before the existing exact
/// libusb validation. The caller holds the rig lock through both checks.
pub fn verify_candidate(
    _rig: &DeviceLock,
    registry_id: u64,
    expected: &Attachment,
) -> Result<(), String> {
    let devices = inventory()?;
    if candidate_matches(&devices, registry_id, expected) {
        Ok(())
    } else {
        Err("The PODxt Live USB attachment changed or its interfaces are unavailable.".into())
    }
}

/// Recheck an observation from a passive scan before opening its USB interface.
/// The caller holds the rig lock through the scan and the exact USB open.
pub fn with_observed_attachment<T>(
    _rig: &DeviceLock,
    observed: &ObservedPodxt,
    open: impl FnOnce(Attachment) -> Result<T, String>,
) -> Result<T, String> {
    open_observed_attachment(observed, &inventory()?, open)
}

fn open_observed_attachment<T>(
    observed: &ObservedPodxt,
    devices: &[ObservedPodxt],
    open: impl FnOnce(Attachment) -> Result<T, String>,
) -> Result<T, String> {
    let index = observed.generation_index(devices).ok_or(
        "The PODxt Live USB attachment selected in Device Check step 1 could not be matched in this scan. Run Device Check step 1 again.",
    )?;
    let attachment = connection_candidate(devices, index).map_err(|reason| {
        let message = passive_readiness_message(Some(reason));
        format!("{message} Run Device Check step 1 again.")
    })?;
    open(attachment)
}

fn candidate_matches(devices: &[ObservedPodxt], registry_id: u64, expected: &Attachment) -> bool {
    devices.iter().any(|device| {
        device.registry_id == registry_id && device.attachment(devices).as_ref() == Some(expected)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: u64, location: u32, address: u8, ports: &[u8], published: bool) -> Record {
        Record {
            vendor: PODXT_MIDI.vendor,
            product: PODXT_MIDI.product,
            registry_id: id,
            location_id: Some(location),
            address: Some(address),
            ports: ports.to_vec(),
            configuration: published.then_some(1),
            interfaces: PublishedInterfaces::Read {
                seen: [published; 2],
                unknown_number: false,
            },
        }
    }

    #[test]
    fn coordinate_gaps_take_precedence_over_ambiguity_and_publication() {
        let ready = record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        for (address, route) in [(true, false), (false, true), (true, true)] {
            let mut probe = ready.clone();
            if address {
                probe.address = None;
            }
            if route {
                probe.route = None;
            }
            probe.interfaces = PublishedInterfaces::IncompleteChildren { seen: [false; 2] };
            let scan = [probe, ready.clone()];
            assert_eq!(
                assess_candidate(&scan, 0),
                Err(PassiveReadinessBlock::MissingCoordinates { address, route }),
            );
            assert_eq!(
                assess_candidate(&scan, 1),
                Err(PassiveReadinessBlock::Ambiguous { matches: 2 }),
            );
        }
    }

    #[test]
    fn ambiguity_counts_a_location_or_route_match_once_and_ignores_unrelated_rows() {
        let ready = record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        let same_location = record(12, 0x01430000, 4, &[4, 5], false).podxt().unwrap();
        let same_route = record(13, 0x01431000, 5, &[4, 3], false).podxt().unwrap();
        assert_eq!(
            assess_candidate(
                &[ready.clone(), same_location, same_route, ready.clone()],
                0
            ),
            Err(PassiveReadinessBlock::Ambiguous { matches: 4 }),
        );

        let unrelated = record(14, 0x01460000, 6, &[4, 6], true).podxt().unwrap();
        let distinct = [ready, unrelated];
        assert!(assess_candidate(&distinct, 0).is_ok());
        assert!(assess_candidate(&distinct, 1).is_ok());
        assert_eq!(
            super::super::macos::ready_attachment(&distinct[0], &distinct).unwrap_err(),
            "Expected one PODxt Live on USB, found 2.",
        );
    }

    #[test]
    fn interface_reasons_require_complete_readable_evidence_for_absence() {
        use super::super::macos::passive_readiness_message;

        let mut observed = record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        for (seen, absent) in [
            ([false, false], "USB interfaces 0 and 1 were absent"),
            ([true, false], "USB interface 1 was absent"),
            ([false, true], "USB interface 0 was absent"),
        ] {
            for (interfaces, block, text) in [
                (
                    PublishedInterfaces::IncompleteChildren { seen },
                    PassiveReadinessBlock::UnreadableChildren { seen },
                    "macOS USB interface list could not be read",
                ),
                (
                    PublishedInterfaces::Read {
                        seen,
                        unknown_number: true,
                    },
                    PassiveReadinessBlock::UnreadableInterfaceNumber { seen },
                    "macOS USB interface publication could not be determined",
                ),
                (
                    PublishedInterfaces::Read {
                        seen,
                        unknown_number: false,
                    },
                    PassiveReadinessBlock::MissingInterfaces { seen },
                    absent,
                ),
            ] {
                observed.interfaces = interfaces;
                let scan = std::slice::from_ref(&observed);
                assert_eq!(assess_candidate(scan, 0), Err(block));
                assert!(observed.attachment(scan).is_none());
                let message = passive_readiness_message(Some(block));
                assert!(message.contains(text));
                if matches!(block, PassiveReadinessBlock::MissingInterfaces { .. }) {
                    assert!(
                        message.contains("Power-cycle the PODxt Live or replug its USB cable.")
                    );
                }
            }
        }

        for interfaces in [
            PublishedInterfaces::Read {
                seen: [true; 2],
                unknown_number: true,
            },
            PublishedInterfaces::IncompleteChildren { seen: [true; 2] },
        ] {
            observed.interfaces = interfaces;
            let scan = std::slice::from_ref(&observed);
            assert_eq!(assess_candidate(scan, 0).ok(), observed.attachment(scan));
            assert!(assess_candidate(scan, 0).is_ok());
        }
        assert!(passive_readiness_message(None).ends_with("Identity unverified."));
    }

    #[test]
    fn exact_unconfigured_attachment_can_start_identity_before_passive_readiness() {
        let mut podxt = record(11, 0x01430000, 3, &[4, 3], false).podxt().unwrap();
        for (configuration, seen, eligible) in [
            (None, [false; 2], true),
            (Some(0), [false; 2], true),
            (Some(0), [true, false], false),
            (Some(1), [true, false], true),
            (Some(2), [false; 2], false),
        ] {
            podxt.configuration = configuration;
            podxt.interfaces = PublishedInterfaces::Read {
                seen,
                unknown_number: false,
            };
            let scan = std::slice::from_ref(&podxt);
            assert!(assess_candidate(scan, 0).is_err());
            assert_eq!(connection_candidate(scan, 0).is_ok(), eligible);
            let manual = open_observed_attachment(&podxt, scan, |attachment| {
                assert_eq!(attachment.path, "1-4.3");
                assert_eq!(attachment.address, 3);
                Ok(())
            });
            assert_eq!(manual.is_ok(), eligible);
        }
    }

    #[test]
    fn ready_open_requires_the_exact_published_attachment() {
        use super::super::macos::ready_attachment_for;

        let first = record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        let expected = first.attachment(std::slice::from_ref(&first)).unwrap();
        let check = |devices: &[ObservedPodxt]| ready_attachment_for(11, &expected, devices);
        assert_eq!(check(std::slice::from_ref(&first)), Ok(expected.clone()));
        assert!(check(&[]).unwrap_err().contains("found 0"));
        assert!(
            check(&[first.clone(), first.clone()])
                .unwrap_err()
                .contains("found 2")
        );

        for changed in [
            record(12, 0x01430000, 3, &[4, 3], true),
            record(11, 0x01430000, 4, &[4, 3], true),
            record(11, 0x01450000, 3, &[4, 5], true),
        ] {
            assert!(
                check(&[changed.podxt().unwrap()])
                    .unwrap_err()
                    .contains("attachment changed")
            );
        }

        let mut unreadable = first;
        unreadable.interfaces = PublishedInterfaces::IncompleteChildren {
            seen: [true, false],
        };
        assert!(
            check(&[unreadable])
                .unwrap_err()
                .contains("USB interface list could not be read")
        );
    }

    #[test]
    fn route_recheck_and_full_generation_recheck_keep_their_distinct_rules() {
        let saved = record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        let current = record(11, 0x01431000, 3, &[4, 3], true).podxt().unwrap();
        let expected = saved.attachment(std::slice::from_ref(&saved)).unwrap();
        let scan = [current];
        assert!(candidate_matches(&scan, saved.registry_id, &expected));
        assert!(saved.attachment(&scan).is_none());
    }

    #[test]
    fn direct_and_populated_hub_are_inventory_even_without_interfaces_or_access() {
        let direct = record(10, 0x01200000, 2, &[2], false);
        let published = record(11, 0x01430000, 3, &[4, 3], true);
        let mut neighbor = record(12, 0x01450000, 4, &[4, 5], true);
        neighbor.product = 0x1234;
        let inventory: Vec<_> = [direct, published, neighbor]
            .into_iter()
            .filter_map(Record::podxt)
            .collect();

        let [unconfigured, behind_hub] = inventory.as_slice() else {
            panic!("both PODxts should be listed");
        };
        assert!(unconfigured.attachment(&inventory).is_none());
        assert_eq!(unconfigured.route(), Some("1-2"));
        let configured_direct = record(10, 0x01200000, 2, &[2], true).podxt().unwrap();
        let direct_candidate = configured_direct
            .attachment(std::slice::from_ref(&configured_direct))
            .unwrap();
        assert_eq!(direct_candidate.path, "1-2");
        assert_eq!(direct_candidate.address, 2);
        let candidate = behind_hub.attachment(&inventory).unwrap();
        assert_eq!(candidate.path, "1-4.3");
        assert_eq!(candidate.address, 3);
        // Even when the connection later reports Busy, inventory only records
        // published services and attachment identity.
        assert!(super::super::macos::open_error(rusb::Error::Busy).contains("busy"));
        assert_eq!(behind_hub.attachment(&inventory), Some(candidate));
        assert!(super::inventory().is_err());
    }

    #[test]
    fn neighbor_hotplug_does_not_replace_the_selected_podxt() {
        let selected = record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        let mut neighbor = record(13, 0x01450000, 5, &[4, 5], true);
        neighbor.vendor = 0xabcd;
        assert!(neighbor.podxt().is_none());
        let current = record(11, 0x01430000, 3, &[4, 3], false).podxt().unwrap();
        assert!(selected.matches_generation(&current));
    }

    #[test]
    fn reused_address_and_ambiguous_location_do_not_supply_the_old_candidate() {
        let first = record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        let replacement = record(12, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        assert!(!first.matches_generation(&replacement));
        let expected = first.attachment(std::slice::from_ref(&first)).unwrap();
        assert!(candidate_matches(
            std::slice::from_ref(&first),
            11,
            &expected
        ));
        assert!(!candidate_matches(
            std::slice::from_ref(&replacement),
            11,
            &expected
        ));
        let ambiguous = [first, replacement];
        assert!(
            ambiguous
                .iter()
                .all(|device| device.attachment(&ambiguous).is_none())
        );
    }

    #[test]
    fn manual_identity_refuses_unmatched_or_ambiguous_attachments_before_open() {
        let observed = record(11, 0x01430000, 3, &[4, 3], false).podxt().unwrap();
        let matching = record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        let replacement = record(12, 0x01430000, 3, &[4, 3], true).podxt().unwrap();
        let changed_location = record(11, 0x01431000, 3, &[4, 3], true).podxt().unwrap();

        for (current, message) in [
            (vec![], "could not be matched in this scan"),
            (
                vec![replacement.clone()],
                "could not be matched in this scan",
            ),
            (vec![changed_location], "could not be matched in this scan"),
            (
                vec![replacement, matching],
                "Multiple USB records match this location or route",
            ),
        ] {
            let error = open_observed_attachment::<()>(&observed, &current, |_| {
                panic!("a refused generation must never reach the USB opener")
            })
            .unwrap_err();
            assert!(error.contains(message), "{error}");
            assert!(error.ends_with("Run Device Check step 1 again."));
        }
    }

    #[test]
    fn manual_identity_reports_same_attachment_readiness_before_open() {
        let observed = record(11, 0x01430000, 3, &[4, 3], false).podxt().unwrap();
        let mut current = observed.clone();
        for (interfaces, message) in [
            (
                PublishedInterfaces::IncompleteChildren {
                    seen: [true, false],
                },
                "macOS USB interface list could not be read",
            ),
            (
                PublishedInterfaces::Read {
                    seen: [true, false],
                    unknown_number: true,
                },
                "macOS USB interface publication could not be determined",
            ),
            (
                PublishedInterfaces::Read {
                    seen: [true, false],
                    unknown_number: false,
                },
                "USB interface 1 was absent from this scan",
            ),
        ] {
            current.interfaces = interfaces;
            let error =
                open_observed_attachment::<()>(&observed, std::slice::from_ref(&current), |_| {
                    panic!("an unready attachment must never reach the USB opener")
                })
                .unwrap_err();
            assert!(error.contains(message), "{error}");
            assert!(error.ends_with("Run Device Check step 1 again."));
        }
    }

    #[test]
    fn manual_identity_opens_the_same_generation_once_after_interfaces_publish() {
        let observed = record(11, 0x01430000, 3, &[4, 3], false).podxt().unwrap();
        assert_eq!(observed.route(), Some("1-4.3"));
        assert!(
            observed
                .attachment(std::slice::from_ref(&observed))
                .is_none()
        );
        let current = [
            record(11, 0x01430000, 3, &[4, 3], true).podxt().unwrap(),
            record(12, 0x01450000, 4, &[4, 5], true).podxt().unwrap(),
        ];
        let mut opens = 0;
        let result = open_observed_attachment(&observed, &current, |attachment| {
            opens += 1;
            assert_eq!(attachment.path, "1-4.3");
            assert_eq!(attachment.address, 3);
            Ok("identity link")
        });
        assert_eq!(result.as_deref(), Ok("identity link"));
        assert_eq!(opens, 1);
    }
}
