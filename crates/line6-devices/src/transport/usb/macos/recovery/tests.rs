use super::*;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

type Calls = Rc<RefCell<Vec<&'static str>>>;

const fn view(configuration: Option<u8>, seen: [bool; 2]) -> View {
    View {
        configuration,
        interfaces: PublishedInterfaces::Read {
            seen,
            unknown_number: false,
        },
    }
}

const ABSENT: View = view(None, [false; 2]);
const PARTIAL: View = view(Some(1), [true, false]);
const PUBLISHED: View = view(Some(1), [true; 2]);

struct FakeRegistry {
    views: VecDeque<Result<View, String>>,
    calls: Calls,
    attempted: bool,
}

impl Registry for FakeRegistry {
    fn inspect(&mut self) -> Result<View, String> {
        self.calls.borrow_mut().push("registry");
        self.views
            .pop_front()
            .expect("unexpected registry observation")
    }

    fn reserve_activation(&mut self) -> Result<(), String> {
        self.calls.borrow_mut().push("reserve");
        if std::mem::replace(&mut self.attempted, true) {
            Err("already attempted".into())
        } else {
            Ok(())
        }
    }

    fn pause(&mut self, duration: Duration) {
        assert_eq!(duration, Duration::from_millis(200));
        self.calls.borrow_mut().push("pause");
    }
}

struct FakeDevice {
    calls: Calls,
    fresh: Result<u8, String>,
    fail: Option<&'static str>,
}

impl FakeDevice {
    fn step(&self, step: &'static str) -> Result<(), String> {
        self.calls.borrow_mut().push(step);
        if self.fail == Some(step) {
            Err(format!("{step} failed"))
        } else {
            Ok(())
        }
    }
}

impl Device for FakeDevice {
    type Handle = Self;

    fn verify_indexed_profiles(&mut self) -> Result<(), String> {
        self.step("indexed descriptors")
    }

    fn open_non_seizing(&mut self) -> Result<Self::Handle, String> {
        self.step("non-seizing open")?;
        Ok(Self {
            calls: Rc::clone(&self.calls),
            fresh: self.fresh.clone(),
            fail: self.fail,
        })
    }

    fn refresh_active_configuration(&mut self) -> Result<(), String> {
        self.step("cache refresh")
    }
}

impl MaintenanceHandle for FakeDevice {
    fn get_configuration(&mut self) -> Result<u8, String> {
        self.step("GET_CONFIGURATION")?;
        self.fresh.clone()
    }

    fn activate_configuration_one(&mut self) -> Result<(), String> {
        self.step("SetConfigurationV2")
    }

    fn close(self) -> Result<(), String> {
        self.step("close")
    }
}

fn fake(views: impl IntoIterator<Item = Result<View, String>>) -> (FakeRegistry, FakeDevice) {
    let calls = Calls::default();
    (
        FakeRegistry {
            views: views.into_iter().collect(),
            calls: Rc::clone(&calls),
            attempted: false,
        },
        FakeDevice {
            calls,
            fresh: Ok(0),
            fail: None,
        },
    )
}

#[test]
fn unconfigured_attachment_activates_once_and_releases_before_publication_and_identity() {
    let (mut registry, mut device) = fake([ABSENT, ABSENT, PARTIAL, PUBLISHED].map(Ok));
    prepare(&mut registry, &mut device, || Ok(())).unwrap();
    device.step("regular identity opener").unwrap();
    assert_eq!(
        *device.calls.borrow(),
        [
            "registry",
            "indexed descriptors",
            "non-seizing open",
            "GET_CONFIGURATION",
            "registry",
            "reserve",
            "SetConfigurationV2",
            "close",
            "registry",
            "pause",
            "registry",
            "cache refresh",
            "regular identity opener",
        ]
    );
}

#[test]
fn configured_or_fresh_one_never_writes() {
    let (mut registry, mut device) = fake([Ok(PUBLISHED)]);
    prepare(&mut registry, &mut device, || Ok(())).unwrap();
    assert_eq!(*device.calls.borrow(), ["registry"]);

    let (mut registry, mut device) = fake([ABSENT, PUBLISHED].map(Ok));
    device.fresh = Ok(1);
    prepare(&mut registry, &mut device, || Ok(())).unwrap();
    assert_eq!(
        *device.calls.borrow(),
        [
            "registry",
            "indexed descriptors",
            "non-seizing open",
            "GET_CONFIGURATION",
            "close",
            "registry",
            "cache refresh",
        ]
    );
}

#[test]
fn in_progress_publication_waits_without_opening_or_writing() {
    let (mut registry, mut device) = fake([PARTIAL, PARTIAL, PUBLISHED].map(Ok));
    prepare(&mut registry, &mut device, || Ok(())).unwrap();
    assert_eq!(
        *device.calls.borrow(),
        ["registry", "registry", "pause", "registry", "cache refresh"]
    );
}

#[test]
fn bad_descriptor_open_conflict_and_bad_configuration_do_not_write() {
    for step in [
        "indexed descriptors",
        "non-seizing open",
        "GET_CONFIGURATION",
    ] {
        let (mut registry, mut device) = fake([Ok(ABSENT)]);
        device.fail = Some(step);
        assert_eq!(
            prepare(&mut registry, &mut device, || Ok(())).unwrap_err(),
            format!("{step} failed")
        );
        assert!(!registry.attempted);
        assert_eq!(
            device.calls.borrow().contains(&"close"),
            step == "GET_CONFIGURATION"
        );
    }

    for fresh in [Ok(2), Err("short read".into())] {
        let (mut registry, mut device) = fake([Ok(ABSENT)]);
        device.fresh = fresh;
        assert!(prepare(&mut registry, &mut device, || Ok(())).is_err());
        assert!(!registry.attempted);
        assert_eq!(device.calls.borrow().last(), Some(&"close"));
    }
}

#[test]
fn changed_or_contradictory_attachment_cannot_activate_after_fresh_zero() {
    for changed in [
        Ok(PUBLISHED),
        Ok(view(Some(0), [true, false])),
        Err("registry generation changed at the same location and address".into()),
    ] {
        let (mut registry, mut device) = fake([Ok(ABSENT), changed]);
        assert!(prepare(&mut registry, &mut device, || Ok(())).is_err());
        assert!(!registry.attempted);
        assert_eq!(device.calls.borrow().last(), Some(&"close"));
    }
}

#[test]
fn checked_close_publication_and_cache_failures_stop_before_identity() {
    for failed in ["SetConfigurationV2", "close", "cache refresh"] {
        let (mut registry, mut device) = fake([ABSENT, ABSENT, PUBLISHED].map(Ok));
        device.fail = Some(failed);
        assert!(prepare(&mut registry, &mut device, || Ok(())).is_err());
        let calls = device.calls.borrow();
        assert_eq!(
            calls
                .iter()
                .filter(|&&step| step == "SetConfigurationV2")
                .count(),
            1
        );
        assert!(calls.contains(&"close"));
        assert_eq!(calls.contains(&"cache refresh"), failed == "cache refresh");
    }

    for publication in [
        vec![Ok(PARTIAL); PUBLICATION_OBSERVATIONS],
        vec![Err("attachment disappeared".into())],
        vec![Ok(view(Some(2), [true; 2]))],
    ] {
        let (mut registry, mut device) =
            fake([Ok(ABSENT), Ok(ABSENT)].into_iter().chain(publication));
        assert!(prepare(&mut registry, &mut device, || Ok(())).is_err());
        let calls = device.calls.borrow();
        assert!(!calls.contains(&"cache refresh"));
        assert!(registry.views.is_empty());
    }
}

#[test]
fn refused_activation_cannot_write_again_after_another_attempt() {
    let (mut registry, mut device) = fake([ABSENT, ABSENT, ABSENT, ABSENT].map(Ok));
    device.fail = Some("SetConfigurationV2");
    assert!(prepare(&mut registry, &mut device, || Ok(())).is_err());
    device.fail = None;
    assert_eq!(
        prepare(&mut registry, &mut device, || Ok(())).unwrap_err(),
        "already attempted"
    );
    assert_eq!(
        device
            .calls
            .borrow()
            .iter()
            .filter(|&&step| step == "SetConfigurationV2")
            .count(),
        1
    );
}

#[test]
fn cancellation_after_fresh_read_closes_without_reserving_a_write() {
    let (mut registry, mut device) = fake([ABSENT, ABSENT].map(Ok));
    let calls = Rc::clone(&device.calls);
    assert_eq!(
        prepare(&mut registry, &mut device, || {
            if calls.borrow().contains(&"GET_CONFIGURATION") {
                Err("cancelled".into())
            } else {
                Ok(())
            }
        }),
        Err("cancelled".into())
    );
    assert!(!registry.attempted);
    assert_eq!(calls.borrow().last(), Some(&"close"));
}
