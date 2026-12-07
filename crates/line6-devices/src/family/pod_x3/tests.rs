use super::{
    CONNECTIONS, TransferType, description,
    fake_startup::{self, Event, Fake},
};

#[test]
fn shared_connection_data_distinguishes_x3_live_and_excludes_pro() {
    for (product, name) in [(0x414a, "POD X3"), (0x414b, "POD X3 Live")] {
        let row = description(0x0e41, product).unwrap();
        assert_eq!(row.name, name);
        assert_eq!((row.audio_interface, row.audio_alternate), (0, 1));
        assert_eq!(
            (
                row.audio_in.address,
                row.audio_in.max_packet,
                row.audio_in.transfer
            ),
            (0x86, 170, TransferType::Isochronous)
        );
        assert_eq!(
            (
                row.audio_out.address,
                row.audio_out.max_packet,
                row.audio_out.transfer
            ),
            (0x02, 46, TransferType::Isochronous)
        );
        assert_eq!((row.control_interface, row.control_alternate), (1, 0));
        assert_eq!(
            (
                row.control_in.address,
                row.control_in.max_packet,
                row.control_in.transfer
            ),
            (0x81, 64, TransferType::Bulk)
        );
        assert_eq!(
            (
                row.control_out.address,
                row.control_out.max_packet,
                row.control_out.transfer
            ),
            (0x01, 64, TransferType::Bulk)
        );
        assert_eq!(
            (
                row.audio.rate_hz,
                row.audio.bits_per_sample,
                row.audio.sample_format
            ),
            (48_000, 24, "S24_3LE")
        );
        assert_eq!(
            (row.audio.playback_channels, row.audio.capture_channels),
            (2, 8)
        );
        assert_eq!(row.audio.capture_pairs, ["main", "tone 1", "tone 2", "raw"]);
        assert!(row.audio.capture_needs_playback_helper);
    }
    assert_eq!(CONNECTIONS.len(), 2);
    assert!(description(0x0e41, 0x414c).is_none());
    assert!(description(0x1234, 0x414a).is_none());
}

fn read_events(address: u16, size: u8) -> Vec<Event> {
    vec![
        Event::VendorOut {
            request: 0x67,
            value: (u16::from(size) << 8) | 0x21,
            index: address,
        },
        Event::DelayMs(2),
        Event::VendorIn {
            request: 0x67,
            value: 0x12,
            index: 0,
            length: 1,
        },
        Event::VendorIn {
            request: 0x67,
            value: 0x13,
            index: 0,
            length: size,
        },
    ]
}

#[test]
fn fake_startup_records_all_requests_in_kernel_order() {
    let mut fake = Fake::default();
    let report = fake_startup::run(&mut fake);
    assert_eq!(report.startup, Ok(()));
    assert_eq!(report.serial, Ok(()));
    let mut expected = vec![
        Event::DelayMs(500),
        Event::VendorOut {
            request: 0x67,
            value: 0x11,
            index: 0,
        },
        Event::VendorIn {
            request: 0x67,
            value: 0x11,
            index: 0,
            length: 3,
        },
    ];
    for address in (0xf000..=0xf080).step_by(8) {
        expected.extend(read_events(address, 8));
    }
    expected.push(Event::SetFeature { value: 1, index: 0 });
    expected.extend(read_events(0x80d0, 4));
    expected.push(Event::RegisterCard);
    assert_eq!(fake.events, expected);
}

#[test]
fn fake_startup_bounds_busy_poll_and_keeps_independent_serial_and_register() {
    let mut fake = Fake {
        status: std::iter::repeat_n(0xff, 50).collect(),
        ..Default::default()
    };
    let report = fake_startup::run(&mut fake);
    assert_eq!(report.startup, Err("synthetic length timeout"));
    assert_eq!(report.serial, Ok(()));
    assert_eq!(
        fake.events
            .iter()
            .filter(|e| **e == Event::DelayMs(2))
            .count(),
        51
    );
    assert!(
        !fake
            .events
            .iter()
            .any(|event| matches!(event, Event::SetFeature { .. }))
    );
    assert!(fake.events.ends_with(&[
        Event::VendorOut {
            request: 0x67,
            value: 0x0421,
            index: 0x80d0
        },
        Event::DelayMs(2),
        Event::VendorIn {
            request: 0x67,
            value: 0x12,
            index: 0,
            length: 1
        },
        Event::VendorIn {
            request: 0x67,
            value: 0x13,
            index: 0,
            length: 4
        },
        Event::RegisterCard
    ]));
}

#[test]
fn fake_startup_preserves_failure_boundaries_and_length_checks() {
    for fail_at in [1, 2, 3, 4, 5, 54] {
        let mut fake = Fake {
            fail_at: Some(fail_at),
            ..Default::default()
        };
        let report = fake_startup::run(&mut fake);
        assert_eq!(
            report.startup,
            Err("synthetic transfer failure"),
            "{fail_at}"
        );
        assert_eq!(report.serial, Ok(()), "{fail_at}");
        assert_eq!(fake.events.last(), Some(&Event::RegisterCard));
    }
    let mut fake = Fake {
        status: [7].into(),
        ..Default::default()
    };
    let report = fake_startup::run(&mut fake);
    assert_eq!(report.startup, Err("synthetic length mismatch"));
    assert_eq!(report.serial, Ok(()));
    let mut fake = Fake {
        fail_at: Some(55),
        ..Default::default()
    };
    let report = fake_startup::run(&mut fake);
    assert_eq!(report.startup, Ok(()));
    assert_eq!(report.serial, Err("synthetic transfer failure"));
    assert_eq!(fake.events.last(), Some(&Event::RegisterCard));
}

#[test]
fn fake_capture_adds_only_the_playback_helper_it_needs() {
    for (playback, capture) in [(false, false), (true, false), (false, true), (true, true)] {
        let intent = fake_startup::stream_intent(playback, capture);
        assert_eq!(intent.playback_pcm, playback);
        assert_eq!(intent.capture_pcm, capture);
        assert_eq!(intent.playback_helper, capture);
    }
}
