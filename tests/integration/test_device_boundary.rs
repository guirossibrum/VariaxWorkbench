//! #471. Exercise the ordinary Cargo-built CLI plus the library this harness links.
#[cfg(not(feature = "test-support"))]
compile_error!("Cargo integration targets must enable the native device test boundary.");

use crate::common;

use std::fs::{self, File};
use variax_workbench::cli_actions::WorkbenchCommand as W;

const REFUSAL: &str = line6_devices::transport::TEST_DEVICE_REFUSAL;

#[test]
fn native_inventory_and_open_refuse_in_the_integration_library() {
    use variax_workbench::device_probe::{LinuxSysfs, OsMetadataSource};
    assert!(
        LinuxSysfs::new()
            .usb_devices()
            .unwrap_err()
            .to_string()
            .contains(REFUSAL)
    );
    assert!(
        LinuxSysfs::new()
            .sound_cards()
            .unwrap_err()
            .to_string()
            .contains(REFUSAL)
    );
    assert_eq!(LinuxSysfs::new().usb_device_address("1-1"), None);
    let root = variax_workbench::rig_check::computer::RootFs { root: "/".into() };
    use variax_workbench::rig_check::computer::FileSource;
    assert_eq!(root.read("proc/asound/cards"), None);
    assert!(root.list("sys/bus/usb/devices").is_empty());

    #[cfg(feature = "usb")]
    {
        use line6_devices::transport::usb;
        let err = usb::enumerate_devices(|_| panic!("test build called libusb"))
            .err()
            .expect("native USB enumeration must refuse");
        assert_eq!(err, REFUSAL);
        assert_eq!(usb::variax_interface::attachments().unwrap_err(), REFUSAL);
    }

    #[cfg(target_os = "linux")]
    {
        use line6_devices::{session::Path, transport::rawmidi};
        assert_eq!(
            rawmidi::find_card(rawmidi::PODXT_LIVE_CARD).unwrap_err(),
            REFUSAL
        );
        let fixture = tempfile::NamedTempFile::new().unwrap();
        let open = rawmidi::RawMidiLink::open_device(fixture.path().into(), Path::PodxtMidi);
        assert!(open.err().unwrap().contains(REFUSAL));
        let input = rawmidi::RawMidiInput::open(fixture.path().into());
        assert_eq!(input.err().unwrap(), REFUSAL);
    }
}

#[test]
fn every_registered_device_command_refuses_native_access_with_full_consent() {
    use variax_workbench::cli_actions::Section;

    let root = tempfile::tempdir().unwrap();
    let affirmative = root.path().join("yes.txt");
    fs::write(&affirmative, "yes\nyes\nyes\nyes\n").unwrap();
    fs::write(
        root.path().join("podxt.txt"),
        "enter-live --yes\ncontrol drive 50 --yes --confirm\nquit\n",
    )
    .unwrap();
    for &command in W::ALL {
        if command.spec().section != Section::Device {
            continue;
        }
        let args: &[&str] = match command {
            W::DeviceCapabilities | W::DeviceFirmware => continue,
            W::DeviceList | W::DeviceCheck => &[],
            W::DeviceStatus | W::DeviceReadCurrent | W::DeviceFollow | W::DeviceTuner => {
                &["podxt", "--yes"]
            }
            W::DevicePodxtDiagnostic => &["tone", "--yes"],
            W::DeviceRecall | W::DeviceReviewLockerChannel => {
                &["podxt", "1A", "--yes", "--confirm"]
            }
            W::DeviceSelectPodxt | W::DeviceRecallLinked => &["1A", "--yes", "--confirm"],
            W::DeviceRecallVariax | W::DeviceSelectVariax => &["Spank", "1", "--yes", "--confirm"],
            W::DeviceReviewCurrentStore => &["podxt", "--yes", "--confirm"],
            W::DeviceStore | W::DeviceStoreCurrent => {
                &["podxt", "1A", "backup", "--yes", "--confirm"]
            }
            W::DeviceVerifyCurrentStoreBackup | W::DeviceVerifyWholeToneBackup => {
                &["podxt", "backup", "--yes", "--confirm"]
            }
            W::DeviceTryCurrentTone => &["--yes", "--confirm"],
            W::DeviceStringVolume => &["preview", "--current", "--yes", "--confirm"],
            W::DeviceDownload => &["podxt", "--output", "new.l6t", "--yes"],
            W::DeviceBackup => &["variax", "--output", "backup", "--yes"],
            W::DevicePodxtStage | W::DevicePodxtEdit => {
                &["podxt", "drive", "50", "--yes", "--confirm"]
            }
            W::DevicePodxtSession => &["podxt", "podxt.txt"],
            W::DeviceVariaxWrite
            | W::DeviceVariaxReadUnmodified
            | W::DeviceVariaxRevert
            | W::DeviceVariaxSync => &[
                "draft.vwb",
                "destination",
                "--slot",
                "0",
                "0",
                "--yes",
                "--confirm",
            ],
            _ => panic!("Add a full-consent invocation for {command:?}"),
        };
        let output = common::workbench_command!("variax-workbench", root.path())
            .current_dir(root.path())
            .args(command.spec().path)
            .args(args)
            .stdin(File::open(&affirmative).unwrap())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && stderr.contains(REFUSAL),
            "{command:?}: {output:?}"
        );
        if command != W::DevicePodxtSession {
            assert_eq!(output.status.code(), Some(3), "{command:?}: {output:?}");
        }
    }
}

#[test]
fn real_rig_check_refuses_before_asking_for_consent() {
    let root = tempfile::tempdir().unwrap();
    let output = common::workbench_command!("variax-workbench", root.path())
        .args(["rig-check", "run"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(REFUSAL),
        "{output:?}"
    );
    assert!(output.stdout.is_empty(), "{output:?}");
    let output = common::workbench_command!("rig-check", root.path())
        .args(["--real", "--text"])
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(REFUSAL),
        "{output:?}"
    );
    assert!(output.stdout.is_empty(), "{output:?}");
}

#[test]
fn windows_driver_status_cli_reports_unavailable_without_native_access() {
    let root = tempfile::tempdir().unwrap();
    let output = common::workbench_command!("variax-workbench", root.path())
        .args(["diagnostics", "windows-driver-status"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let expected = if cfg!(windows) {
        "Windows USB driver status is unavailable in this build."
    } else {
        "USB driver status is available on Windows only."
    };
    assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
}
