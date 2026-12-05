//! Linux collectors (#250): `/etc/os-release`, `/proc` and `/sys` through a
//! [`FileSource`]. The app passes the real root; tests and practice mode
//! pass a synthetic tree.

use super::{FileSource, Line, MemFs, UsbDevice, UsbInterface, UsbView};
use crate::device_probe::{EXPECTED_POD_DRIVER, EXPECTED_VARIAX_DRIVER, parse_sound_cards};
use crate::rig_check::redact::Redactor;

const USB: &str = "sys/bus/usb/devices";
/// Runtime CPU features worth reporting for the maths profile.
const CPU_FEATURES: [&str; 8] = [
    "fma", "avx", "avx2", "sse4_2", "f16c", "asimd", "fphp", "neon",
];

fn os_release(source: &dyn FileSource) -> Vec<Line> {
    let Some(text) = text(source, "etc/os-release").or_else(|| text(source, "usr/lib/os-release"))
    else {
        return vec![
            ("Distribution".into(), "unknown (no os-release)".into()),
            ("Distribution version".into(), "unknown".into()),
        ];
    };
    let field = |key: &str| {
        text.lines()
            .filter_map(|line| line.strip_prefix(&format!("{key}=")))
            .map(|value| value.trim().trim_matches('"').trim())
            .find(|value| !value.is_empty())
            .map(str::to_owned)
    };
    vec![
        (
            "Distribution".into(),
            field("PRETTY_NAME")
                .or_else(|| field("NAME"))
                .unwrap_or_else(|| "unknown".into()),
        ),
        (
            "Distribution version".into(),
            field("VERSION_ID")
                .or_else(|| field("BUILD_ID"))
                .unwrap_or_else(|| "rolling or unknown".into()),
        ),
    ]
}

/// Step 0.1: operating system, kernel, processor and build.
pub fn system(source: &dyn FileSource) -> Vec<Line> {
    let mut lines = vec![("Operating system".to_string(), "Linux".to_string())];
    lines.extend(os_release(source));
    lines.push((
        "Kernel".into(),
        text(source, "proc/sys/kernel/osrelease").unwrap_or_else(|| "unknown".into()),
    ));
    lines.push((
        "Architecture".into(),
        text(source, "proc/sys/kernel/arch").unwrap_or_else(|| std::env::consts::ARCH.into()),
    ));
    let cpuinfo = source.read("proc/cpuinfo").unwrap_or_default();
    let value = |keys: &[&str]| {
        cpuinfo
            .lines()
            .filter_map(|line| line.split_once(':'))
            .map(|(key, value)| (key.trim(), value.trim()))
            .find_map(|(key, value)| (keys.contains(&key) && !value.is_empty()).then_some(value))
    };
    lines.push((
        "CPU model".into(),
        value(&["model name", "Model", "Hardware", "cpu model"])
            .unwrap_or("unknown")
            .into(),
    ));
    let flags = value(&["flags", "Features"]).filter(|flags| {
        flags.split_whitespace().all(|flag| {
            flag.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
    });
    let features = flags.map_or_else(
        || "unknown".into(),
        |flags| {
            let present: Vec<_> = CPU_FEATURES
                .into_iter()
                .filter(|feature| flags.split_whitespace().any(|flag| flag == *feature))
                .collect();
            if present.is_empty() {
                format!("none of {}", CPU_FEATURES.join(", "))
            } else {
                present.join(", ")
            }
        },
    );
    lines.push(("CPU features (runtime)".into(), features));
    let count = cpuinfo
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(key, value)| key.trim() == "processor" && value.trim().parse::<u32>().is_ok())
        .count();
    lines.push((
        "CPU count".into(),
        if count == 0 {
            "unknown".into()
        } else {
            count.to_string()
        },
    ));
    lines.extend(super::build_lines());
    lines
}

fn hex16(text: Option<String>) -> Option<u16> {
    u16::from_str_radix(text?.trim(), 16).ok()
}

fn text(source: &dyn FileSource, path: &str) -> Option<String> {
    source
        .read(path)
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
}

fn permissions(mode: u32) -> String {
    let bits = ['r', 'w', 'x'];
    let mut out = String::from("c");
    for shift in [6, 3, 0] {
        for (i, c) in bits.iter().enumerate() {
            out.push(if (mode >> (shift + 2 - i as u32)) & 1 == 1 {
                *c
            } else {
                '-'
            });
        }
    }
    out
}

/// Step 0.2: USB devices, drivers per interface, nodes and permissions.
pub fn usb(source: &dyn FileSource, libusb: &str) -> UsbView {
    let mut devices = Vec::new();
    let entries = source.directory_entries(USB);
    let inventory_available = entries.is_some();
    let entries = entries.unwrap_or_default();
    let mut incomplete_devices = 0;
    for name in entries
        .iter()
        .filter(|n| !n.contains(':') && !n.starts_with("usb"))
    {
        let base = format!("{USB}/{name}");
        let (Some(vendor), Some(product)) = (
            hex16(source.read(&format!("{base}/idVendor"))),
            hex16(source.read(&format!("{base}/idProduct"))),
        ) else {
            incomplete_devices += 1;
            continue;
        };
        let bus = text(source, &format!("{base}/busnum")).and_then(|t| t.parse().ok());
        let address = text(source, &format!("{base}/devnum")).and_then(|t| t.parse().ok());
        let interfaces = entries
            .iter()
            .filter(|n| n.starts_with(&format!("{name}:")))
            .filter_map(|interface| {
                let path = format!("{USB}/{interface}");
                let number =
                    u8::from_str_radix(&text(source, &format!("{path}/bInterfaceNumber"))?, 16)
                        .ok()?;
                Some(UsbInterface {
                    number,
                    driver: source.link_name(&format!("{path}/driver")),
                })
            })
            .collect();
        let node = match (bus, address) {
            (Some(bus), Some(address)) => {
                let path = format!("dev/bus/usb/{bus:03}/{address:03}");
                source.mode(&path).map(|(mode, uid, gid)| {
                    format!("/{path} {} uid {uid} gid {gid}", permissions(mode))
                })
            }
            _ => None,
        };
        devices.push(UsbDevice {
            port: name.clone(),
            vendor,
            product,
            name: text(source, &format!("{base}/product")),
            manufacturer: text(source, &format!("{base}/manufacturer")),
            serial: text(source, &format!("{base}/serial")),
            speed: text(source, &format!("{base}/speed")).filter(|value| {
                value
                    .parse::<f64>()
                    .is_ok_and(|speed| speed.is_finite() && speed > 0.0)
            }),
            bus,
            address,
            interfaces,
            node,
        });
    }
    let mut redactor = Redactor::default();
    for serial in devices.iter().filter_map(|device| device.serial.as_deref()) {
        redactor.add_serial(serial);
    }
    // Keep the serial for attachment matching, but sanitize every descriptor
    // before the same device is used by step cards and the report.
    for device in &mut devices {
        for value in [&mut device.name, &mut device.manufacturer]
            .into_iter()
            .flatten()
        {
            *value = redactor.apply(value);
        }
    }
    let mut lines = vec![
        ("libusb".into(), libusb.into()),
        (
            "USB devices".into(),
            if inventory_available {
                devices.len().to_string()
            } else {
                "unavailable".into()
            },
        ),
    ];
    if incomplete_devices != 0 {
        lines.push((
            "USB entries without valid IDs".into(),
            incomplete_devices.to_string(),
        ));
    }
    for device in &devices {
        let mut description = device.describe();
        if device.node.is_none() {
            description.push_str(" (node metadata unavailable)");
        }
        lines.push((format!("USB {}", device.port), description));
    }
    for device in devices.iter().filter(|d| d.is_podxt_live()) {
        for (interface, expected) in [(0, EXPECTED_POD_DRIVER), (1, EXPECTED_VARIAX_DRIVER)] {
            let bound = match device
                .interfaces
                .iter()
                .find(|entry| entry.number == interface)
            {
                Some(entry) => entry.driver.as_deref().unwrap_or("(no driver)"),
                None => "(interface information unavailable)",
            };
            let ok = bound.replace('_', "-") == expected;
            lines.push((
                format!("PODxt Live interface {interface} driver"),
                format!(
                    "{bound}{}",
                    if ok {
                        " (expected)".to_string()
                    } else {
                        format!(" (expected {expected})")
                    }
                ),
            ));
        }
    }
    if let Some(cards) = source.read("proc/asound/cards") {
        match parse_sound_cards(&cards) {
            Ok(cards) => {
                for card in cards {
                    lines.push((
                        format!("Sound card {}", card.index),
                        redactor.apply(&format!("{} ({})", card.id, card.name)),
                    ));
                }
            }
            Err(error) => lines.push((
                "Sound cards".into(),
                format!("unreadable: {}", redactor.apply(&error.to_string())),
            )),
        }
    } else {
        lines.push(("Sound cards".into(), "unavailable".into()));
    }
    for node in source
        .list("dev/snd")
        .iter()
        .filter(|n| n.starts_with("midi"))
    {
        if let Some((mode, uid, gid)) = source.mode(&format!("dev/snd/{node}")) {
            lines.push((
                format!("MIDI node metadata /dev/snd/{node}"),
                format!("{} uid {uid} gid {gid}", permissions(mode)),
            ));
        }
    }
    let rules_dirs = [
        "etc/udev/rules.d",
        "usr/lib/udev/rules.d",
        "lib/udev/rules.d",
    ];
    let mut rules_available = false;
    let rules: Vec<String> = rules_dirs
        .iter()
        .flat_map(|dir| {
            let entries = source.directory_entries(dir);
            rules_available |= entries.is_some();
            entries
                .unwrap_or_default()
                .into_iter()
                .filter(|name| {
                    let lower = name.to_ascii_lowercase();
                    lower.ends_with(".rules")
                        && (lower.contains("line6")
                            || lower.contains("variax")
                            || lower.contains("pod"))
                })
                .map(move |name| format!("/{dir}/{name}"))
        })
        .collect();
    lines.push((
        "udev rule filename matches".into(),
        if !rules_available {
            "unavailable".into()
        } else if rules.is_empty() {
            "none found".into()
        } else {
            redactor.apply(&rules.join(", "))
        },
    ));
    UsbView {
        inventory_available,
        devices,
        lines,
    }
}

/// A synthetic Linux machine with a PODxt Live, for practice mode and tests.
pub fn synthetic_machine(podxt_present: bool, variax_driver_bound: bool) -> MemFs {
    let mut fs = MemFs::default();
    fs.file(
        "etc/os-release",
        "NAME=\"Practice Linux\"\nPRETTY_NAME=\"Practice Linux (simulated)\"\nVERSION_ID=\"1.0\"\n",
    )
    .file("proc/sys/kernel/osrelease", "6.0.0-practice\n")
    .file("proc/sys/kernel/arch", "x86_64\n")
    .file(
        "proc/cpuinfo",
        "processor\t: 0\nmodel name\t: Practice CPU (simulated)\nflags\t\t: fpu sse4_2 avx avx2 fma\n\nprocessor\t: 1\nmodel name\t: Practice CPU (simulated)\nflags\t\t: fpu sse4_2 avx avx2 fma\n",
    )
    .file(
        "proc/asound/cards",
        " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n                      HDA Intel PCH at 0xf7f10000 irq 32\n",
    );
    let hub = format!("{USB}/1-1");
    fs.file(&format!("{hub}/idVendor"), "1d6b\n")
        .file(&format!("{hub}/idProduct"), "0002\n")
        .file(&format!("{hub}/product"), "Practice hub\n")
        .file(&format!("{hub}/speed"), "480\n")
        .file(&format!("{hub}/busnum"), "1\n")
        .file(&format!("{hub}/devnum"), "2\n");
    if podxt_present {
        let base = format!("{USB}/1-2");
        fs.file(&format!("{base}/idVendor"), "0e41\n")
            .file(&format!("{base}/idProduct"), "4650\n")
            .file(&format!("{base}/product"), "PODxt Live\n")
            .file(&format!("{base}/manufacturer"), "Line 6\n")
            .file(&format!("{base}/serial"), "PRACTICE0001\n")
            .file(&format!("{base}/speed"), "12\n")
            .file(&format!("{base}/busnum"), "1\n")
            .file(&format!("{base}/devnum"), "5\n")
            .node("dev/bus/usb/001/005", 0o664, 0, 0)
            .node("dev/snd/midiC1D0", 0o660, 0, 92);
        for (n, driver) in [(0, Some("snd-usb-pod")), (1, Some("snd-usb-variax"))] {
            let path = format!("{USB}/1-2:1.{n}");
            fs.file(&format!("{path}/bInterfaceNumber"), &format!("{n:02x}\n"));
            let driver = if n == 1 && !variax_driver_bound {
                None
            } else {
                driver
            };
            if let Some(driver) = driver {
                fs.link(
                    &format!("{path}/driver"),
                    &format!("../../../../../../bus/usb/drivers/{driver}"),
                );
            }
        }
        fs.file(
            "proc/asound/card1/pcm0p/info",
            "card: 1\ndevice: 0\nid: PODxt Live\nname: PODxt Live\nsubdevices_count: 1\n",
        )
        .file("proc/asound/card1/pcm0p/sub0/hw_params", "closed\n")
        .file(
            "proc/asound/card1/pcm0c/info",
            "card: 1\ndevice: 0\nid: PODxt Live\nname: PODxt Live\nsubdevices_count: 1\n",
        )
        .file("proc/asound/card1/pcm0c/sub0/hw_params", "closed\n")
        .node("run/user/1000/pipewire-0", 0o666, 1000, 1000);
        let cards = fs.files["proc/asound/cards"].clone()
            + " 1 [PODxtLive      ]: PODxtLive - PODxt Live\n                      Line 6 PODxt Live at USB 1:5\n";
        fs.file("proc/asound/cards", &cards);
    }
    fs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(lines: &'a [Line], name: &str) -> &'a str {
        &lines.iter().find(|(n, _)| n == name).unwrap().1
    }

    #[test]
    fn system_lines_come_from_the_injected_tree() {
        let mut fs = synthetic_machine(true, true);
        fs.file(
            "etc/os-release",
            "NAME=Arch\nPRETTY_NAME=\"Arch Linux\"\nBUILD_ID=rolling\n",
        );
        let lines = system(&fs);
        assert_eq!(value(&lines, "Distribution"), "Arch Linux");
        assert_eq!(value(&lines, "Distribution version"), "rolling");
        assert_eq!(value(&lines, "Kernel"), "6.0.0-practice");
        assert_eq!(value(&lines, "CPU model"), "Practice CPU (simulated)");
        assert_eq!(
            value(&lines, "CPU features (runtime)"),
            "fma, avx, avx2, sse4_2"
        );
        assert_eq!(value(&lines, "CPU count"), "2");
        assert_eq!(value(&lines, "Maths profile"), crate::math::PROFILE);
        let mut arm = MemFs::default();
        arm.file(
            "proc/cpuinfo",
            "processor : 0\nFeatures : fp asimd evtstrm\nModel : Raspberry Pi 4\n",
        );
        let lines = system(&arm);
        assert_eq!(value(&lines, "CPU model"), "Raspberry Pi 4");
        assert_eq!(value(&lines, "CPU features (runtime)"), "asimd");
        assert_eq!(value(&lines, "Distribution"), "unknown (no os-release)");
    }

    #[test]
    fn missing_or_empty_system_values_are_unknown() {
        let mut fs = MemFs::default();
        let missing = system(&fs);
        for field in [
            "Kernel",
            "Distribution version",
            "CPU model",
            "CPU features (runtime)",
            "CPU count",
        ] {
            assert_eq!(value(&missing, field), "unknown", "{field}");
        }
        fs.file("usr/lib/os-release", "NAME=Fallback Linux\nVERSION_ID=1\n");
        let fallback = system(&fs);
        assert_eq!(value(&fallback, "Distribution"), "Fallback Linux");
        assert_eq!(value(&fallback, "Distribution version"), "1");

        fs.file(
            "etc/os-release",
            "PRETTY_NAME=\" \"\nNAME=Linux\nVERSION_ID=\"\"\n",
        )
        .file("proc/sys/kernel/osrelease", " \n")
        .file(
            "proc/cpuinfo",
            "processor: bad\nmodel name: \nflags: invalid-list!\n",
        );
        let partial = system(&fs);
        assert_eq!(value(&partial, "Distribution"), "Linux");
        assert_eq!(
            value(&partial, "Distribution version"),
            "rolling or unknown"
        );
        for field in ["Kernel", "CPU model", "CPU features (runtime)", "CPU count"] {
            assert_eq!(value(&partial, field), "unknown", "{field}");
        }

        fs.file("proc/cpuinfo", "processor: 0\nflags: fpu\n");
        let valid = system(&fs);
        assert_eq!(value(&valid, "CPU count"), "1");
        assert!(value(&valid, "CPU features (runtime)").starts_with("none of "));
    }

    #[test]
    fn empty_and_unavailable_usb_inventories_are_distinct() {
        let mut fs = MemFs::default();
        let unavailable = usb(&fs, "unavailable");
        assert!(!unavailable.inventory_available);
        assert_eq!(value(&unavailable.lines, "USB devices"), "unavailable");
        assert_eq!(value(&unavailable.lines, "Sound cards"), "unavailable");
        assert_eq!(
            value(&unavailable.lines, "udev rule filename matches"),
            "unavailable"
        );

        fs.directory(USB).directory("etc/udev/rules.d");
        let empty = usb(&fs, "unavailable");
        assert!(empty.inventory_available);
        assert_eq!(value(&empty.lines, "USB devices"), "0");
        assert_eq!(
            value(&empty.lines, "udev rule filename matches"),
            "none found"
        );
    }

    #[test]
    fn malformed_usb_values_cannot_pass_as_valid_metadata() {
        let mut fs = synthetic_machine(true, true);
        fs.file(&format!("{USB}/1-2:1.0/bInterfaceNumber"), "100\n")
            .file(&format!("{USB}/1-2/devnum"), "invalid\n")
            .file(&format!("{USB}/1-2/speed"), "NaN\n")
            .file(&format!("{USB}/1-3/idVendor"), "not hex\n")
            .file("etc/udev/rules.d/75-line6.rules", "fixture");
        let view = usb(&fs, "unavailable");
        assert_eq!(value(&view.lines, "USB entries without valid IDs"), "1");
        let pod = view.podxt_lives()[0];
        assert_eq!(pod.driver(0), None);
        assert_eq!(pod.driver(1), Some("snd-usb-variax"));
        assert_eq!(pod.address, None);
        assert_eq!(pod.speed, None);
        assert_eq!(
            value(&view.lines, "PODxt Live interface 0 driver"),
            "(interface information unavailable) (expected snd-usb-pod)"
        );
        let description = value(&view.lines, "USB 1-2");
        assert!(
            description.contains("address ?, speed ? Mbit/s"),
            "{description}"
        );
        assert!(
            description.contains("node metadata unavailable"),
            "{description}"
        );
        assert_eq!(
            value(&view.lines, "udev rule filename matches"),
            "/etc/udev/rules.d/75-line6.rules"
        );
    }

    #[test]
    fn usb_devices_drivers_and_permissions() {
        let fs = synthetic_machine(true, true);
        let view = usb(&fs, "1.0.27.11882");
        let pods = view.podxt_lives();
        assert_eq!(pods.len(), 1);
        let pod = pods[0];
        assert_eq!(pod.port, "1-2");
        assert_eq!((pod.bus, pod.address), (Some(1), Some(5)));
        assert_eq!(pod.speed.as_deref(), Some("12"));
        assert_eq!(pod.driver(0), Some("snd-usb-pod"));
        assert_eq!(pod.driver(1), Some("snd-usb-variax"));
        assert_eq!(
            pod.node.as_deref(),
            Some("/dev/bus/usb/001/005 crw-rw-r-- uid 0 gid 0")
        );
        assert_eq!(
            value(&view.lines, "PODxt Live interface 1 driver"),
            "snd-usb-variax (expected)"
        );
        assert_eq!(value(&view.lines, "Sound card 1"), "PODxtLive (PODxt Live)");
        assert_eq!(
            value(&view.lines, "MIDI node metadata /dev/snd/midiC1D0"),
            "crw-rw---- uid 0 gid 92"
        );
        assert_eq!(value(&view.lines, "libusb"), "1.0.27.11882");
        let unbound = usb(&synthetic_machine(true, false), "x");
        assert_eq!(
            value(&unbound.lines, "PODxt Live interface 1 driver"),
            "(no driver) (expected snd-usb-variax)"
        );
        assert!(
            usb(&synthetic_machine(false, true), "x")
                .podxt_lives()
                .is_empty()
        );
    }
}
