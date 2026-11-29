use super::*;
use crate::{
    identity_stage::{bridge_reply, guitar_reply},
    variax_live_buffer::{Rendering, prepare_rendered, render},
};
use line6_devices::session::{Path as LinkPath, Request as _};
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
    fail_release: bool,
    verifying_guitar: Cell<bool>,
}

struct LinkScript<'a> {
    fake: &'a Fake,
    route: LinkPath,
    steps: VecDeque<Step>,
    reply: Option<Vec<u8>>,
    elapsed: Duration,
}

impl Link for LinkScript<'_> {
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
                vec![identity(guitar_reply())]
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
            if link.fake.fail_release && !pod && !verifying_guitar {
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
            id: path.into(),
            location: Some(Location {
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

fn readback(steps: &mut Vec<Step>, image: &Image) {
    start(steps);
    steps.extend(procedures::chunks().into_iter().map(|span| {
        let start = usize::from(span.start()) * 3;
        let end = start + usize::from(span.count()) * 3;
        let reply = header(0x3c)
            .into_iter()
            .chain(nibbles(&image[start..end]))
            .chain([0xf7])
            .collect();
        (span.bytes(), Some(reply))
    }));
    finish(steps);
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
    let wrap = |steps: &mut Vec<Step>, command: Vec<u8>, reply| {
        steps.push((header(0)[..6].to_vec(), None));
        steps.push((command, None));
        steps.push((vec![0xf7], reply));
    };
    // The draft changes the final character's word in the guitar name.
    let word = procedures::METADATA.start / 3 + 1;
    let index = (word as u32).to_be_bytes();
    let payload = [0x3b, 1, 0, 0, 0, 0, 0]
        .into_iter()
        .chain(nibbles(&index[1..]))
        .chain(nibbles(&updated[word * 3..][..3]))
        .collect();
    steps.push((vec![0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7], None));
    wrap(steps, vec![0x2a, 1], None);
    wrap(
        steps,
        payload,
        Some(header(0x71).into_iter().chain([0xf7]).collect()),
    );
    wrap(steps, vec![0x4c, 0], None);
    wrap(steps, vec![0x2a, 0], None);
    steps.push((vec![0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7], None));
}

fn execute(
    rig: &Fake,
    source: &Rendering,
    document: &EditorDocument,
    unit: Option<&str>,
    baseline: &mut Option<Baseline>,
    paths: &[&str],
) -> Result<String, String> {
    run(
        (unit, Mode::Automatic),
        document,
        baseline,
        &Trace::begin(Endpoint::Variax),
        || Ok(inventory(paths)),
        rig,
        |model, previous| prepare_rendered(source, model, previous),
    )
}

#[test]
fn full_then_difference_reverify_and_preserve_the_unsaved_draft() {
    let temp = tempfile::tempdir().unwrap();
    let source = Rendering::load(&temp.path().join("preferences")).unwrap();
    let mut document = fixture();
    document.apply(|preset| preset.rename("Model1")).unwrap();
    let image = render(document.preset(), &source.models, false).unwrap();
    let mut steps = vec![identity(guitar_reply())];
    start(&mut steps);
    steps.extend(upload_packets(&image));
    finish(&mut steps);
    readback(&mut steps, &image);
    let rig = Fake {
        script: steps.into(),
        ..Fake::default()
    };
    let mut baseline = None;

    let unit = Some("variax:8-2.1");
    let paths = ["8-3", "8-2.1"];
    execute(&rig, &source, &document, unit, &mut baseline, &paths).unwrap();
    assert!(rig.opened.borrow().iter().all(|(path, _)| path == "8-2.1"));
    assert_eq!(*baseline.as_ref().unwrap().image, image);
    assert_eq!(rig.releases.get(), 3);
    assert!(document.is_dirty());

    document.apply(|preset| preset.rename("Model2")).unwrap();
    let mut updated = render(document.preset(), &source.models, false).unwrap();
    let checksum = updated.len() - 3;
    updated[checksum..].copy_from_slice(&image[checksum..]);
    let mut steps = vec![identity(guitar_reply())];
    readback(&mut steps, &image);
    difference(&mut steps, &updated);
    readback(&mut steps, &updated);
    rig.script.replace(steps);
    let pending = document.pending_changes();

    execute(&rig, &source, &document, unit, &mut baseline, &paths).unwrap();
    assert_eq!(*baseline.unwrap().image, updated);
    assert_eq!(rig.releases.get(), 6);
    assert!(!pending.is_empty());
    assert_eq!(document.pending_changes(), pending);
    document.save_as(&temp.path().join("saved.vwm")).unwrap();
    assert!(document.pending_changes().is_empty());
}

#[test]
fn stale_baseline_refuses_before_a_difference_and_discards_the_proof() {
    let source = Rendering::load(std::path::Path::new("unused-preferences-path")).unwrap();
    let document = fixture();
    let image = render(document.preset(), &source.models, false).unwrap();
    let mut actual = image;
    actual[0] ^= 1;
    let mut steps = vec![identity(guitar_reply())];
    readback(&mut steps, &actual);
    let rig = Fake {
        script: steps.into(),
        ..Fake::default()
    };
    let mut baseline = Some(Baseline {
        location: inventory(&["8-2.1"]).pop().unwrap().location.unwrap(),
        slot: document.selection(),
        model: document.preset().clone(),
        image: Box::new(image),
    });
    let error = execute(&rig, &source, &document, None, &mut baseline, &["8-2.1"]).unwrap_err();
    assert!(error.contains("Prior edit-buffer verification"));
    assert!(baseline.is_none());
    assert_eq!(rig.releases.get(), 3);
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
    let mut baseline = None;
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
    assert!(baseline.is_none());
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
            fail_release,
            ..Fake::default()
        };
        let mut baseline = None;
        let error = execute(&rig, &source, &document, None, &mut baseline, &["8-2.1"]).unwrap_err();
        assert!(error.contains("active model was not verified"), "{error}");
        assert_eq!(error.contains("Checked release also failed"), fail_release);
        assert_eq!(rig.releases.get(), 3);
        assert!(baseline.is_none());
    }
}

#[test]
fn manual_send_uses_full_upload_even_with_a_same_selection_baseline() {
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
    readback(&mut steps, &image);
    let rig = Fake {
        script: steps.into(),
        ..Fake::default()
    };
    let mut baseline = Some(Baseline {
        location: inventory(&["8-2.1"]).pop().unwrap().location.unwrap(),
        slot: document.selection(),
        model: document.preset().clone(),
        image: Box::new(before),
    });
    run(
        (None, Mode::Manual),
        &document,
        &mut baseline,
        &Trace::begin(Endpoint::Variax),
        || Ok(inventory(&["8-2.1"])),
        &rig,
        |model, previous| {
            assert!(previous.is_none());
            prepare_rendered(&source, model, previous)
        },
    )
    .unwrap();
    assert_eq!(*baseline.unwrap().image, image);
    assert!(document.is_dirty());
    assert_eq!(rig.releases.get(), 3);
}
