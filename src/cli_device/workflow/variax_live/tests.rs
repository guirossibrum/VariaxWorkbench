#[cfg(feature = "usb")]
use super::super::tests::{VARIAX_500_ROUTES, variax_route_fixture};
use super::*;
use crate::{
    identity_stage::{bridge_reply, guitar_reply},
    variax_live_buffer::{Rendering, prepare_rendered, render},
};
use line6_devices::session::Path as LinkPath;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::Duration,
};

type Step = (Vec<u8>, Option<Vec<u8>>);

#[derive(Default)]
struct Fake {
    script: RefCell<Vec<Step>>,
    opened: RefCell<Vec<(String, ProductProfile)>>,
    releases: Cell<usize>,
    cancel_on_upload: bool,
    stopping: Cell<bool>,
    fail_release: Cell<bool>,
    verifying_guitar: Cell<bool>,
    guitar_500_route: Option<RouteClass>,
    guitar_route: Option<RouteClass>,
}

struct LinkScript<'a> {
    fake: &'a Fake,
    route: LinkPath,
    steps: VecDeque<Step>,
    reply: Option<Vec<u8>>,
    elapsed: Duration,
}

impl Link for LinkScript<'_> {
    fn route_class(&self) -> RouteClass {
        if self.route == LinkPath::VariaxViaPodxt {
            self.fake
                .guitar_500_route
                .or(self.fake.guitar_route)
                .unwrap_or(RouteClass::Unspecified)
        } else {
            RouteClass::Unspecified
        }
    }

    fn path(&self) -> LinkPath {
        self.route
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (expected, reply) = self.steps.pop_front().expect("unexpected write");
        assert_eq!(bytes, expected);
        self.reply = reply;
        if self.fake.cancel_on_upload && bytes.starts_with(&header(0x43)) {
            self.fake.stopping.set(true);
        }
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.elapsed += wait;
        Ok(self.reply.take())
    }

    fn elapsed(&self) -> Duration {
        self.elapsed
    }

    fn pause(&mut self, wait: Duration) {
        self.elapsed += wait;
    }
}

impl Backend for Fake {
    type Lease = ();

    fn begin(&self) -> Result<(), Failure> {
        Ok(())
    }

    fn stopping(&self) -> bool {
        self.stopping.get()
    }

    fn verify_guitar(
        &self,
        lease: &(),
        location: &Location,
        trace: &Trace,
    ) -> Result<Evidence, Failure> {
        self.verifying_guitar.set(true);
        self.with_link(lease, location, ProductProfile::Variax600, trace, |link| {
            verify_on(link, ProductProfile::Variax600, &|| self.stopping())
                .map(|identity| Evidence::from_identity(&identity, Family::Variax))
        })
    }

    fn with_link<T>(
        &self,
        _: &(),
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        work: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        self.opened
            .borrow_mut()
            .push((location.path.clone(), profile));
        let pod = profile == ProductProfile::PodxtLive;
        let verifying_guitar = self.verifying_guitar.replace(false);
        let (route, steps) = if pod {
            (
                LinkPath::PodxtMidi,
                vec![(
                    line6_devices::identity::REQUEST.to_vec(),
                    Some(bridge_reply()),
                )],
            )
        } else {
            let steps = if verifying_guitar {
                let mut reply = guitar_reply();
                if self.guitar_500_route.is_some() {
                    reply[10] = 0;
                }
                vec![identity(reply)]
            } else {
                self.script.take()
            };
            (LinkPath::VariaxViaPodxt, steps)
        };
        let link = LinkScript {
            fake: self,
            route,
            steps: steps.into(),
            reply: None,
            elapsed: Duration::ZERO,
        };
        checked_link(link, trace, work, |link| {
            assert!(link.steps.is_empty(), "missing requests: {:?}", link.steps);
            link.fake.releases.set(link.fake.releases.get() + 1);
            if link.fake.fail_release.get() && !pod && !verifying_guitar {
                Err("Fake checked release failed.".into())
            } else {
                Ok(())
            }
        })
    }
}

fn fixture() -> EditorDocument {
    let bytes = include_bytes!("../../../../tests/fixtures/synthetic-host-preset.vwm");
    EditorDocument::from_preset(
        PresetFile::parse(bytes.to_vec()).unwrap(),
        "fixture.vwm".into(),
    )
}

fn inventory(paths: &[&str]) -> Vec<Bridge> {
    paths
        .iter()
        .enumerate()
        .map(|(index, &path)| Bridge {
            standalone_variax: false,
            id: path.into(),
            location: Some(Location {
                standalone_variax: false,
                path: path.into(),
                address: (index + 7) as u8,
            }),
            detail: None,
        })
        .collect()
}

fn header(command: u8) -> [u8; 7] {
    [0xf0, 0, 1, 0x0c, 7, 0, command]
}

fn nibbles(bytes: &[u8]) -> impl Iterator<Item = u8> {
    bytes
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|word| word.iter().rev().flat_map(|byte| [byte & 15, byte >> 4]))
}

fn identity(bytes: Vec<u8>) -> Step {
    (line6_devices::identity::REQUEST.to_vec(), Some(bytes))
}

fn start(steps: &mut Vec<Step>) {
    steps.extend([
        (vec![0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7], None),
        (vec![0xf0, 0, 1, 0x0c, 7, 0, 0x2a, 1, 0xf7], None),
    ]);
}

fn finish(steps: &mut Vec<Step>) {
    steps.extend([
        (vec![0xf0, 0, 1, 0x0c, 7, 0, 0x2a, 0, 0xf7], None),
        (vec![0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7], None),
    ]);
}

fn upload_packets(image: &Image) -> Vec<Step> {
    let frame: Vec<_> = header(0x43)
        .into_iter()
        .chain([4, 4, 4, 0, 0, 0])
        .chain(nibbles(image))
        .chain([0xf7])
        .collect();
    frame
        .chunks(256)
        .map(|packet| (packet.to_vec(), None))
        .collect()
}

fn difference(steps: &mut Vec<Step>, updated: &Image) {
    // The draft changes the final character's word in the guitar name.
    let word = procedures::METADATA.start / 3 + 1;
    let index = (word as u32).to_be_bytes();
    let payload = [0x3b, 1, 0, 0, 0, 0, 0]
        .into_iter()
        .chain(nibbles(&index[1..]))
        .chain(nibbles(&updated[word * 3..][..3]))
        .collect();
    start(steps);
    steps.extend([
        (header(0)[..6].to_vec(), None),
        (payload, None),
        (vec![0xf7], None),
    ]);
    finish(steps);
}

fn execute(
    rig: &Fake,
    source: &Rendering,
    document: &EditorDocument,
    unit: Option<&str>,
    baseline: &mut Buffers,
    paths: &[&str],
) -> Result<String, String> {
    run(
        (unit, Mode::Automatic),
        document,
        baseline,
        &Trace::begin(Endpoint::Variax),
        || Ok(inventory(paths)),
        rig,
        |model, previous, tone| match tone {
            Some(position) => Ok(Send::Tone(position)),
            None => prepare_rendered(source, model, previous)
                .map(|program| Send::Program(Box::new(program))),
        },
    )
}

#[test]
fn full_then_difference_preserves_the_unsaved_draft() {
    for route in [
        RouteClass::LinuxVariaxViaPodxtUsb,
        RouteClass::WindowsVariaxViaPodxtUsb,
    ] {
        let temp = tempfile::tempdir().unwrap();
        let source = Rendering::load(&temp.path().join("preferences")).unwrap();
        let mut document = fixture();
        document.apply(|preset| preset.rename("Model1")).unwrap();
        let image = render(document.preset(), &source.models, false).unwrap();
        let mut steps = vec![identity(guitar_reply())];
        start(&mut steps);
        steps.extend(upload_packets(&image));
        finish(&mut steps);
        let rig = Fake {
            script: steps.into(),
            guitar_route: Some(route),
            ..Fake::default()
        };
        let mut baseline = Buffers::default();

        let unit = Some("variax:8-2.1");
        let paths = ["8-3", "8-2.1"];
        execute(&rig, &source, &document, unit, &mut baseline, &paths).unwrap();
        assert!(rig.opened.borrow().iter().all(|(path, _)| path == "8-2.1"));
        assert_eq!(*baseline.current.as_ref().unwrap().image, image);
        assert_eq!(rig.releases.get(), 3);
        assert!(document.is_dirty());

        document.apply(|preset| preset.rename("Model2")).unwrap();
        let mut updated = render(document.preset(), &source.models, false).unwrap();
        let checksum = updated.len() - 3;
        updated[checksum..].copy_from_slice(&image[checksum..]);
        let mut steps = vec![identity(guitar_reply())];
        difference(&mut steps, &updated);
        rig.script.replace(steps);
        let pending = document.pending_changes();

        execute(&rig, &source, &document, unit, &mut baseline, &paths).unwrap();
        assert_eq!(*baseline.current.unwrap().image, updated);
        assert_eq!(rig.releases.get(), 6);
        assert!(!pending.is_empty());
        assert_eq!(document.pending_changes(), pending);
        document.save_as(&temp.path().join("saved.vwm")).unwrap();
        assert!(document.pending_changes().is_empty());
    }
}

#[test]
fn alternate_tuning_toggle_transcript_on_each_cli_route() {
    use crate::edit::TUNING;

    let temp = tempfile::tempdir().unwrap();
    let source = Rendering::load(&temp.path().join("preferences")).unwrap();
    let trace = Trace::begin(Endpoint::Variax);
    let routes = [
        RouteClass::LinuxVariaxViaPodxtUsb,
        RouteClass::LinuxVariaxViaPodxtRawMidi,
        RouteClass::MacVariaxViaPodxtUsb,
        RouteClass::MacVariaxViaPodxtInterrupt,
        RouteClass::WindowsVariaxViaPodxtUsb,
        RouteClass::LinuxVariaxUsbInterface,
        RouteClass::MacVariaxUsbInterface,
        RouteClass::WindowsVariaxUsbInterface,
    ];
    for enabled in [true, false] {
        let mut document = fixture();
        document
            .apply(|preset| preset.set_enabled(TUNING, !enabled))
            .unwrap();
        let before = document.preset().clone();
        document
            .apply(|preset| preset.set_enabled(TUNING, enabled))
            .unwrap();
        let muted = render(document.preset(), &source.models, true).unwrap();
        let final_image = render(document.preset(), &source.models, false).unwrap();
        assert_ne!(muted, final_image);

        for route in routes {
            for changed_words in [true, false] {
                let standalone = route.is_variax_usb_interface();
                let mut bridges = inventory(&["8-2.1"]);
                bridges[0].standalone_variax = standalone;
                let location = bridges[0].location.as_mut().unwrap();
                location.standalone_variax = standalone;

                // Choose a tracked image with exactly one changed word or
                // no changed words relative to the muted transition image.
                let mut baseline_image = muted;
                if changed_words {
                    baseline_image[0] ^= 1;
                }
                procedures::set_firmware_checksum(&mut baseline_image);
                let mut buffers = Buffers {
                    current: Some(Baseline {
                        location: location.clone(),
                        slot: document.selection(),
                        model: before.clone(),
                        image: Box::new(baseline_image),
                        tone_sent: false,
                    }),
                    audition: None,
                };

                let mut steps = vec![identity(guitar_reply())];
                if !standalone {
                    steps.push((vec![0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7], None));
                }
                steps.push((vec![0xf0, 0, 1, 0x0c, 7, 0, 0x2a, 1, 0xf7], None));
                if changed_words {
                    let payload = [0x3b, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
                        .into_iter()
                        .chain(nibbles(&muted[..3]))
                        .collect();
                    steps.extend([
                        (header(0)[..6].to_vec(), None),
                        (payload, None),
                        (vec![0xf7], None),
                    ]);
                }
                steps.extend(upload_packets(&final_image));
                steps.push((vec![0xf0, 0, 1, 0x0c, 7, 0, 0x2a, 0, 0xf7], None));
                if !standalone {
                    steps.push((vec![0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7], None));
                }

                let rig = Fake {
                    script: steps.into(),
                    guitar_route: Some(route),
                    ..Fake::default()
                };
                run(
                    (None, Mode::Automatic),
                    &document,
                    &mut buffers,
                    &trace,
                    || Ok(bridges),
                    &rig,
                    |model, previous, tone| {
                        assert!(tone.is_none());
                        prepare_rendered(&source, model, previous)
                            .map(|program| Send::Program(Box::new(program)))
                    },
                )
                .unwrap_or_else(|error| {
                    panic!("{route:?}, enabled={enabled}, diff={changed_words}: {error}")
                });
                assert_eq!(*buffers.current.unwrap().image, final_image);
                assert_eq!(rig.releases.get(), if standalone { 2 } else { 3 });
            }
        }
    }
}

#[test]
fn bad_guitar_identity_and_ambiguous_or_wrong_family_targets_never_send() {
    let source = Rendering::load(std::path::Path::new("unused-preferences-path")).unwrap();
    let document = fixture();
    let mut reply = guitar_reply();
    reply[15] = b'1';
    let rig = Fake {
        script: vec![identity(reply)].into(),
        ..Fake::default()
    };
    let mut baseline = Buffers::default();
    let paths = ["8-2.1", "8-3"];

    for (unit, expected) in [
        (None, "--unit ID"),
        (Some("podxt:8-3"), "No matching device unit"),
    ] {
        let error = execute(&rig, &source, &document, unit, &mut baseline, &paths).unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert!(rig.opened.borrow().is_empty());
    }
    let error = execute(
        &rig,
        &source,
        &document,
        Some("variax:8-3"),
        &mut baseline,
        &paths,
    )
    .unwrap_err();
    assert!(error.contains("firmware 3.10"), "{error}");
    assert_eq!(
        *rig.opened.borrow(),
        [
            ("8-3".into(), ProductProfile::PodxtLive),
            ("8-3".into(), ProductProfile::Variax600),
            ("8-3".into(), ProductProfile::Variax600),
        ]
    );
    assert_eq!(rig.releases.get(), 3);
    assert!(baseline.current.is_none());
}

#[test]
fn partial_upload_cancellation_ends_sysex_and_checks_release() {
    let source = Rendering::load(std::path::Path::new("unused-preferences-path")).unwrap();
    let document = fixture();
    let image = render(document.preset(), &source.models, false).unwrap();
    for fail_release in [false, true] {
        let mut steps = vec![identity(guitar_reply())];
        start(&mut steps);
        steps.push(upload_packets(&image).remove(0));
        steps.push((vec![0xf7], None));
        finish(&mut steps);
        let rig = Fake {
            script: steps.into(),
            cancel_on_upload: true,
            fail_release: fail_release.into(),
            ..Fake::default()
        };
        let mut baseline = Buffers::default();
        let error = execute(&rig, &source, &document, None, &mut baseline, &["8-2.1"]).unwrap_err();
        assert!(
            error.contains("active model could not be confirmed"),
            "{error}"
        );
        assert_eq!(error.contains("Checked release also failed"), fail_release);
        assert_eq!(rig.releases.get(), 3);
        assert!(baseline.current.is_none());
    }
}

#[test]
fn manual_send_uses_full_upload_even_with_a_same_selection_baseline() {
    assert_full_upload_with_baseline(Mode::Manual);
}

#[test]
fn open_audition_uses_one_full_upload_even_with_a_same_selection_baseline() {
    assert_full_upload_with_baseline(Mode::OpenAudition);
}

fn assert_full_upload_with_baseline(mode: Mode) {
    let source = Rendering::load(std::path::Path::new("unused-preferences-path")).unwrap();
    let mut document = fixture();
    let before = render(document.preset(), &source.models, false).unwrap();
    document
        .apply(|preset| preset.rename("Manual send"))
        .unwrap();
    let image = render(document.preset(), &source.models, false).unwrap();
    let mut steps = vec![identity(guitar_reply())];
    start(&mut steps);
    steps.extend(upload_packets(&image));
    finish(&mut steps);
    for route in [
        RouteClass::LinuxVariaxViaPodxtUsb,
        RouteClass::WindowsVariaxViaPodxtUsb,
    ] {
        let rig = Fake {
            script: steps.clone().into(),
            guitar_route: Some(route),
            ..Fake::default()
        };
        let mut baseline = Buffers {
            current: Some(Baseline {
                location: inventory(&["8-2.1"]).pop().unwrap().location.unwrap(),
                slot: document.selection(),
                model: document.preset().clone(),
                image: Box::new(before),
                tone_sent: false,
            }),
            ..Buffers::default()
        };
        run(
            (None, mode),
            &document,
            &mut baseline,
            &Trace::begin(Endpoint::Variax),
            || Ok(inventory(&["8-2.1"])),
            &rig,
            |model, previous, tone| {
                assert!(previous.is_none());
                assert!(tone.is_none());
                prepare_rendered(&source, model, previous)
                    .map(|program| Send::Program(Box::new(program)))
            },
        )
        .unwrap();
        assert_eq!(*baseline.current.unwrap().image, image);
        assert!(document.is_dirty());
        assert_eq!(rig.releases.get(), 3);
    }
}

#[test]
fn same_draft_sends_nothing_and_tone_only_change_sends_cc_79() {
    let source = Rendering::load(std::path::Path::new("unused-preferences-path")).unwrap();
    let mut document = fixture();
    document
        .apply(|preset| preset.set_parameter(crate::edit::WIRING, 0x200005, 0, 1))
        .unwrap();
    let image = render(document.preset(), &source.models, false).unwrap();
    let paths = ["8-2.1"];
    let mut baseline = Buffers {
        current: Some(Baseline {
            location: inventory(&paths).pop().unwrap().location.unwrap(),
            slot: document.selection(),
            model: document.preset().clone(),
            image: Box::new(image),
            tone_sent: false,
        }),
        ..Buffers::default()
    };
    let rig = Fake::default();
    let report = execute(&rig, &source, &document, None, &mut baseline, &paths).unwrap();
    assert!(report.contains("unchanged"));
    assert!(rig.opened.borrow().is_empty());

    document
        .apply(|preset| preset.set_parameter(crate::edit::WIRING, 0x200004, 1, 0.5f32.to_bits()))
        .unwrap();
    let mut steps = vec![identity(guitar_reply())];
    start(&mut steps);
    steps.push((vec![0xb0, 79, 63], None));
    finish(&mut steps);
    rig.script.replace(steps);
    execute(&rig, &source, &document, None, &mut baseline, &paths).unwrap();
    assert_eq!(rig.releases.get(), 3);
    let baseline = baseline.current.unwrap();
    assert_eq!(*baseline.image, image);
    assert_eq!(baseline.model.as_bytes(), document.preset().as_bytes());
}

#[test]
fn disabled_tuning_edits_skip_transport_and_enable_uploads_staged_values() {
    use crate::{
        edit::TUNING,
        session_log::{SessionLog, Severity},
        variax_tuning::PITCH,
    };

    let temp = tempfile::tempdir().unwrap();
    let source = Rendering::load(&temp.path().join("preferences")).unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(temp.path().join("logs")), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Variax);
    let mut document = fixture();
    document
        .apply(|preset| preset.set_enabled(TUNING, false))
        .unwrap();
    let before = document.preset().clone();
    let old_image = render(&before, &source.models, false).unwrap();
    let paths = ["8-2.1"];
    let mut baseline = Buffers {
        current: Some(Baseline {
            location: inventory(&paths).pop().unwrap().location.unwrap(),
            slot: document.selection(),
            model: before.clone(),
            image: Box::new(old_image),
            tone_sent: false,
        }),
        ..Buffers::default()
    };
    let rig = Fake::default();
    document
        .apply(|preset| preset.set_parameter(TUNING, PITCH, 0, (-5_i32) as u32))
        .unwrap();

    assert!(
        run(
            (None, Mode::Automatic),
            &document,
            &mut baseline,
            &trace,
            || Ok(inventory(&paths)),
            &rig,
            |_, _, _| panic!("a disabled-tuning-only edit must not prepare a send"),
        )
        .unwrap()
        .contains("unchanged")
    );
    assert!(rig.opened.borrow().is_empty());
    assert_eq!(rig.releases.get(), 0);
    let retained = baseline.current.as_ref().unwrap();
    assert_eq!(retained.model.as_bytes(), before.as_bytes());
    assert_eq!(*retained.image, old_image);
    assert_eq!(
        document.preset().parameter(TUNING, PITCH).unwrap().bits as i32,
        -5
    );

    drop(guard);
    let logged = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(logged.lines().any(|line| {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        record["action"]["id"] == "live_dispatch"
            && record["action"]["command"] == "live_edit_update"
            && record["action"]["stage"] == "admission"
            && record["disposition"] == "no_op"
    }));

    document
        .apply(|preset| preset.set_enabled(TUNING, true))
        .unwrap();
    let muted = render(document.preset(), &source.models, true).unwrap();
    let full = render(document.preset(), &source.models, false).unwrap();
    let mut steps = vec![identity(guitar_reply())];
    start(&mut steps);
    steps.extend(transition_packets(&old_image, &muted));
    steps.extend(upload_packets(&full));
    finish(&mut steps);
    rig.script.replace(steps);

    execute(&rig, &source, &document, None, &mut baseline, &paths).unwrap();
    assert_eq!(*baseline.current.unwrap().image, full);
    assert_eq!(rig.releases.get(), 3);
}

fn transition_packets(before: &Image, muted: &Image) -> Vec<Step> {
    let changed: Vec<_> = before
        .as_chunks::<3>()
        .0
        .iter()
        .zip(muted.as_chunks::<3>().0)
        .enumerate()
        .take(before.len() / 3 - 1)
        .filter_map(|(word, (old, new))| (old != new).then_some((word, new)))
        .collect();
    assert!(!changed.is_empty());
    let mut payload = vec![0x3b];
    for run in changed.chunk_by(|(first, _), (second, _)| *second == first + 1) {
        payload.extend(nibbles(&(run.len() as u32).to_be_bytes()[1..]));
        payload.extend(nibbles(&(run[0].0 as u32).to_be_bytes()[1..]));
        for (_, word) in run {
            payload.extend(nibbles(*word));
        }
    }
    std::iter::once((header(0)[..6].to_vec(), None))
        .chain(payload.chunks(256).map(|chunk| (chunk.to_vec(), None)))
        .chain(std::iter::once((vec![0xf7], None)))
        .collect()
}

#[test]
fn audition_cancel_uploads_the_first_retained_buffer_even_after_the_document_changes() {
    use crate::{
        cli_device::variax_live::{Request, request},
        session_log::{SessionLog, Severity},
    };

    // #518: cancellation must send the retained guitar image, even if the
    // open document and successive auditions are different from that image.
    let temp = tempfile::tempdir().unwrap();
    let source = Rendering::load(&temp.path().join("preferences")).unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(temp.path().join("logs")), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Variax);
    let paths = ["8-2.1"];
    let mut document = fixture();
    document.apply(|preset| preset.rename("Model1")).unwrap();
    let mut expected = render(document.preset(), &source.models, false).unwrap();
    let mut steps = vec![identity(guitar_reply())];
    start(&mut steps);
    steps.extend(upload_packets(&expected));
    finish(&mut steps);
    let rig = Fake {
        script: steps.into(),
        ..Fake::default()
    };
    let mut buffers = Buffers::default();
    execute(&rig, &source, &document, None, &mut buffers, &paths).unwrap();

    document.apply(|preset| preset.rename("Model2")).unwrap();
    let mut steps = vec![identity(guitar_reply())];
    expected = render(document.preset(), &source.models, false).unwrap();
    difference(&mut steps, &expected);
    rig.script.replace(steps);
    execute(&rig, &source, &document, None, &mut buffers, &paths).unwrap();
    assert_ne!(*buffers.current.as_ref().unwrap().image, expected);

    for name in ["Audition1", "Audition2"] {
        let mut audition = fixture();
        audition.apply(|preset| preset.rename(name)).unwrap();
        let image = render(audition.preset(), &source.models, false).unwrap();
        let mut steps = vec![identity(guitar_reply())];
        start(&mut steps);
        steps.extend(upload_packets(&image));
        finish(&mut steps);
        rig.script.replace(steps);
        run(
            (None, Mode::Audition { restore: false }),
            &audition,
            &mut buffers,
            &trace,
            || Ok(inventory(&paths)),
            &rig,
            |model, previous, tone| {
                assert!(previous.is_none());
                assert!(tone.is_none());
                prepare_rendered(&source, model, previous)
                    .map(|program| Send::Program(Box::new(program)))
            },
        )
        .unwrap();
    }

    buffers.selection_changed();
    document.apply(|preset| preset.rename("Unsent")).unwrap();
    let draft = document.preset().as_bytes().to_vec();
    let flags = ["--cancel".into(), "--yes".into(), "--confirm".into()];
    let Request::Send { unit, mode } = request(&flags, Mode::Audition { restore: false }).unwrap()
    else {
        panic!("confirmed cancellation must dispatch a send");
    };
    let mut steps = vec![identity(guitar_reply())];
    start(&mut steps);
    steps.extend(upload_packets(&expected));
    finish(&mut steps);
    rig.script.replace(steps);
    let message = run(
        (unit, mode),
        &document,
        &mut buffers,
        &trace,
        || Ok(inventory(&paths)),
        &rig,
        |_, _, _| panic!("restore must use the retained program image"),
    )
    .unwrap();
    assert!(message.contains("Restored"));
    assert_eq!(rig.releases.get(), 15);
    assert_eq!(document.preset().as_bytes(), draft);
    assert!(document.is_dirty());
    let restored = buffers.current.unwrap();
    assert_eq!(*restored.image, expected);
    assert_eq!(restored.model.name(), "Model2");
    assert!(buffers.audition.is_none());

    drop(guard);
    let logged = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(logged.lines().any(|line| {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        record["action"]["id"] == "librarian_audition"
            && record["action"]["restore"] == true
            && record["disposition"] == "applied"
    }));
}

#[test]
fn audition_cancel_without_a_retained_buffer_on_the_selected_route_sends_nothing() {
    let document = fixture();
    let paths = ["8-2.1", "8-2.2"];
    let rig = Fake::default();
    let mut buffers = Buffers {
        current: Some(Baseline {
            location: inventory(&paths)[0].location.clone().unwrap(),
            slot: None,
            model: document.preset().clone(),
            image: Box::new([0; procedures::PROGRAM_BYTES]),
            tone_sent: false,
        }),
        ..Buffers::default()
    };
    let error = run(
        (Some("variax:8-2.2"), Mode::Audition { restore: true }),
        &document,
        &mut buffers,
        &Trace::begin(Endpoint::Variax),
        || Ok(inventory(&paths)),
        &rig,
        |_, _, _| panic!("restore must never send the open document"),
    )
    .unwrap_err();
    assert!(error.contains("No retained guitar working buffer"));
    assert!(rig.opened.borrow().is_empty());
    assert_eq!(rig.releases.get(), 0);
    assert!(buffers.current.is_some());
}

#[test]
fn audition_cancel_restores_a_successful_intervening_send() {
    for mode in [Mode::Manual, Mode::Automatic] {
        check_intervening_send(mode, false);
    }
}

#[test]
fn audition_cancel_keeps_the_original_snapshot_after_an_unconfirmed_send() {
    check_intervening_send(Mode::Manual, true);
}

fn check_intervening_send(intervening: Mode, fail_release: bool) {
    let temp = tempfile::tempdir().unwrap();
    let source = Rendering::load(&temp.path().join("preferences")).unwrap();
    let trace = Trace::begin(Endpoint::Variax);
    let rig = Fake::default();
    let mut buffers = Buffers::default();
    let models = ["Model1", "Model2", "Model3", "Model4"].map(|name| {
        let mut document = fixture();
        document.apply(|preset| preset.rename(name)).unwrap();
        let image = render(document.preset(), &source.models, false).unwrap();
        (document, image)
    });
    let [a, b, c, d] = &models;

    let mut send = |mode, document: &EditorDocument, image: &Image, delta| {
        let mut steps = vec![identity(guitar_reply())];
        if delta {
            difference(&mut steps, image);
        } else {
            start(&mut steps);
            steps.extend(upload_packets(image));
            finish(&mut steps);
        }
        rig.script.replace(steps);
        run(
            (None, mode),
            document,
            &mut buffers,
            &trace,
            || Ok(inventory(&["8-2.1"])),
            &rig,
            |model, previous, tone| {
                assert!(tone.is_none());
                assert!(
                    !matches!(mode, Mode::Audition { restore: true }),
                    "Cancel must use the retained image"
                );
                prepare_rendered(&source, model, previous)
                    .map(|program| Send::Program(Box::new(program)))
            },
        )
    };

    // #518: A send, B audition, C send, D audition, then Cancel.
    let audition = Mode::Audition { restore: false };
    send(Mode::Manual, &a.0, &a.1, false).unwrap();
    send(audition, &b.0, &b.1, false).unwrap();
    rig.fail_release.set(fail_release);
    let result = send(
        intervening,
        &c.0,
        &c.1,
        matches!(intervening, Mode::Automatic),
    );
    if fail_release {
        assert!(result.unwrap_err().contains("Fake checked release failed"));
    } else {
        result.unwrap();
    }
    rig.fail_release.set(false);
    send(audition, &d.0, &d.1, false).unwrap();

    let expected = if fail_release { a } else { c };
    send(Mode::Audition { restore: true }, &d.0, &expected.1, false).unwrap();
    let restored = buffers.current.unwrap();
    assert_eq!(*restored.image, expected.1);
    assert_eq!(restored.model.name(), expected.0.preset().name());
    assert!(buffers.audition.is_none());
    assert_eq!(rig.releases.get(), 15);
}

#[cfg(feature = "usb")]
#[test]
fn variax_500_automatic_edits_manual_sends_and_audition_stop_before_upload_on_all_routes() {
    let document = fixture();
    for route in VARIAX_500_ROUTES
        .into_iter()
        .chain([RouteClass::WindowsVariaxViaPodxtUsb])
    {
        for mode in [
            Mode::Automatic,
            Mode::Manual,
            Mode::Audition { restore: false },
        ] {
            if matches!(mode, Mode::Automatic)
                && !crate::hardware_gates::VARIAX_500_LIVE_EDIT_LOCKED
            {
                continue;
            }
            let fake = Fake {
                guitar_500_route: Some(route),
                ..Fake::default()
            };
            let result = run(
                (None, mode),
                &document,
                &mut Buffers::default(),
                &Trace::begin(Endpoint::Variax),
                || Ok(variax_route_fixture(route)),
                &fake,
                |_, _, _| Ok(Send::Tone(0.5)),
            );
            let error = result.unwrap_err();
            assert!(error.contains("Variax 500"), "{route:?}: {error}");
            let opens = if route.is_variax_usb_interface() {
                1
            } else {
                2
            };
            assert_eq!(fake.opened.borrow().len(), opens);
            assert_eq!(fake.releases.get(), opens);
        }
    }
}

#[cfg(feature = "usb")]
#[test]
fn variax_live_rechecks_the_admitted_family_before_upload_on_each_route() {
    let document = fixture();
    let model = document.preset();
    let source = Rendering::load(std::path::Path::new("unused-preferences-path")).unwrap();
    let program = Send::Program(Box::new(prepare_rendered(&source, model, None).unwrap()));
    let final_image = render(model, &source.models, false).unwrap();
    let trace = Trace::begin(Endpoint::Variax);

    for route in VARIAX_500_ROUTES
        .into_iter()
        .chain([RouteClass::WindowsVariaxViaPodxtUsb])
    {
        for (expected_500, member, version, accepted) in [
            (true, 0, b"0310", true),
            (true, 0, b"0309", false),
            (true, 4, b"0310", false),
            (false, 0, b"0310", false),
        ] {
            let mut reply = guitar_reply();
            reply[10] = member;
            reply[12..16].copy_from_slice(version);
            let mut steps = vec![identity(reply)];
            if accepted {
                start(&mut steps);
                steps.extend(upload_packets(&final_image));
                finish(&mut steps);
                if route.is_variax_usb_interface() {
                    steps.remove(1);
                    steps.pop();
                }
            }
            let rig = Fake {
                guitar_route: Some(route),
                script: steps.into(),
                ..Fake::default()
            };
            let inventory = variax_route_fixture(route);
            let location = inventory[0].location.as_ref().unwrap();
            let result = rig.with_variax_editor_link(&(), location, &trace, |link| {
                let mut log = trace.clone();
                let mut session = Session::new(link, &BufferWrite, &mut log);
                send_buffer(&mut session, &program, None, expected_500, &trace, &|| {
                    false
                })
            });
            if accepted {
                assert_eq!(result.unwrap(), final_image, "{route:?}");
            } else {
                assert_eq!(result.unwrap_err().state, State::Unverified, "{route:?}");
            }
            assert_eq!(rig.releases.get(), 1);
        }
    }
}
