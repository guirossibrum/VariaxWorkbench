use super::*;
use crate::session::{Link, Path, RouteClass, testing::Fake};

fn assert_submissions(route: RouteClass, length: usize, sizes: &[usize], pause_ms: u64) {
    let mut message = vec![0xf0];
    message.extend((0..=0x7f).cycle().take(length - 2));
    message.push(0xf7);

    let mut offset = 0;
    let script = sizes
        .iter()
        .map(|size| {
            let end = offset + size;
            let send = message[offset..end].to_vec();
            offset = end;
            (send, vec![])
        })
        .collect();
    assert_eq!(offset, length);

    let mut link = Fake::from_bytes(Path::new("workbench-hd-fake"), script);
    link.route = route;
    let caps = link.route_caps().workbench_hd.unwrap();
    let pause = Duration::from_millis(pause_ms);
    let mut expected_clock = Duration::ZERO;
    for (slice, pause_after_success) in caps.sysex_slices(&message) {
        assert_eq!(link.elapsed(), expected_clock);
        link.write(slice).unwrap();
        link.pause(pause_after_success);
        expected_clock += pause;
    }

    link.assert_finished();
    assert_eq!(link.writes.len(), sizes.len());
    assert_eq!(link.elapsed(), expected_clock);
}

#[test]
fn usb_interface_submits_the_long_buffer_once_on_both_routes() {
    for route in [
        RouteClass::LinuxVariaxUsbInterface,
        RouteClass::MacVariaxUsbInterface,
    ] {
        assert_submissions(route, 6572, &[6572], 0);
    }
}

const LONG_SLICES: [usize; 13] = [
    512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 428,
];

#[test]
fn pod_hd_paces_every_long_buffer_slice_including_the_remainder() {
    assert_submissions(RouteClass::PodHdVdi, 6572, &LONG_SLICES, 5);
}

#[test]
fn helix_paces_every_long_buffer_slice_including_the_remainder() {
    assert_submissions(RouteClass::HelixVdi, 6572, &LONG_SLICES, 5);
}

#[test]
fn pacing_on_vdi_hosts_starts_at_513_bytes() {
    for route in [RouteClass::PodHdVdi, RouteClass::HelixVdi] {
        assert_submissions(route, 512, &[512], 0);
        assert_submissions(route, 513, &[512, 1], 5);
        assert_submissions(route, 1024, &[512, 512], 5);
    }
}

#[test]
fn original_port_flags_and_voice_statuses_match_h02() {
    let direct = RouteClass::LinuxVariaxUsbInterface
        .capabilities()
        .workbench_hd
        .unwrap();
    let pod_hd = RouteClass::PodHdVdi.capabilities().workbench_hd.unwrap();
    let helix = RouteClass::HelixVdi.capabilities().workbench_hd.unwrap();
    let both = WorkbenchHdCaps::from_original_port_name("POD HD500X / Helix LT");
    assert_eq!(
        WorkbenchHdCaps::from_original_port_name("pod hd / helix"),
        direct
    );
    assert_eq!(
        WorkbenchHdCaps::from_original_port_name("Line 6 POD HD500X"),
        pod_hd
    );
    assert_eq!(
        WorkbenchHdCaps::from_original_port_name("Line 6 Helix Rack"),
        helix
    );
    assert!(both.pod_hd && both.helix);
    assert_eq!(both.sysex_slices(&[0; 513]).count(), 2);

    for caps in [direct, pod_hd] {
        assert_eq!(caps.program_change_status(), 0xc0);
        for status in [0xb0, 0xb5, 0xbf, 0xc0, 0xc5, 0xcf] {
            assert!(caps.accepts_voice_status(status));
        }
    }
    for caps in [helix, both] {
        assert_eq!(caps.program_change_status(), 0xcf);
        for status in [0xbf, 0xcf] {
            assert!(caps.accepts_voice_status(status));
        }
        for status in [0xb0, 0xb5, 0xc0, 0xc5] {
            assert!(!caps.accepts_voice_status(status));
        }
    }
    for caps in [direct, pod_hd, helix, both] {
        for status in [0x90, 0xdf, 0xf0] {
            assert!(!caps.accepts_voice_status(status));
        }
    }
}

#[test]
fn legacy_and_unknown_routes_do_not_offer_workbench_hd_host_policy() {
    for route in [
        RouteClass::LinuxVariaxViaPodxtUsb,
        RouteClass::MacVariaxViaPodxtUsb,
        RouteClass::LinuxVariaxViaPodxtRawMidi,
        RouteClass::MacVariaxViaPodxtInterrupt,
        RouteClass::LinuxPodxtRawMidi,
        RouteClass::MacPodxtInterrupt,
        RouteClass::LinuxUsbInterrupt,
        RouteClass::MacUsbInterrupt,
        RouteClass::WindowsWinMm,
        RouteClass::Unspecified,
    ] {
        assert_eq!(route.capabilities().workbench_hd, None, "{route:?}");
    }
}
