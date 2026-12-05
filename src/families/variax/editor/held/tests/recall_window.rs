//! Checked recall with a fake input boundary on the real held command queue.
use super::{AllowAll, Arc, AtomicBool, Command, Duration, Held, Link, Ordering, Quiet, Session};
use line6_devices::{
    family::variax::{
        FollowUpdate, Preset, RELEASE_LIBRARY_BRIDGE, VariaxRequest, decode_follow_event,
        procedures::{
            Image, PROGRAM_BYTES, SavedRecall, chunks, recall_saved, set_firmware_checksum,
        },
    },
    midi::{Event, ReceiveObserver},
    session::{Path, Request, RouteClass},
};
use std::{
    cell::Cell,
    collections::VecDeque,
    sync::{Mutex, mpsc},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    QueuedWithoutBoundary,
    Ordered,
    ChangedAfterReadback,
}

#[derive(Debug, PartialEq, Eq)]
enum Publication {
    Withheld,
    Verified,
}

#[derive(Default)]
struct SelectorWindow {
    slot: Mutex<Option<Preset>>,
    revoked: AtomicBool,
}

impl SelectorWindow {
    fn validate(&self, starting: Preset) -> Result<(), &'static str> {
        if !self.revoked.load(Ordering::Acquire) && *self.slot.lock().unwrap() == Some(starting) {
            Ok(())
        } else {
            Err("selector observation changed")
        }
    }
}

impl ReceiveObserver for SelectorWindow {
    fn event(&self, event: &Event) {
        if let Some(FollowUpdate::ProgramChange(slot)) = decode_follow_event(event)
            && self.slot.lock().unwrap().replace(slot).is_some()
        {
            self.gap();
        }
    }

    fn gap(&self) {
        self.revoked.store(true, Ordering::Release);
    }
}

struct ExpectedWrite {
    bytes: Vec<u8>,
    reply: Option<Vec<u8>>,
}

fn expected_writes(
    input: Input,
    target: Preset,
    intervening: Preset,
    image: &Image,
) -> VecDeque<ExpectedWrite> {
    if input == Input::QueuedWithoutBoundary {
        return VecDeque::new();
    }

    // Same bridge/session sequence and span reply layout as the family
    // checked-reads fixture. Each reply is released only by its request.
    let mut script = VecDeque::new();
    for selection in [None, Some(target)] {
        let mut bridge_on = RELEASE_LIBRARY_BRIDGE;
        bridge_on[6] = 1;
        for bytes in [bridge_on.to_vec(), VariaxRequest::SessionOn.bytes()] {
            script.push_back(ExpectedWrite { bytes, reply: None });
        }
        if let Some(slot) = selection {
            script.push_back(ExpectedWrite {
                bytes: VariaxRequest::Program(slot).bytes(),
                reply: None,
            });
        }
        for span in chunks() {
            let start = usize::from(span.start()) * 3;
            let end = start + usize::from(span.count()) * 3;
            let reply = [0xf0, 0, 1, 0x0c, 7, 0, 0x3c]
                .into_iter()
                .chain(
                    image[start..end]
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .flat_map(|word| word.iter().rev().flat_map(|byte| [byte & 15, byte >> 4])),
                )
                .chain([0xf7])
                .collect();
            script.push_back(ExpectedWrite {
                bytes: span.bytes(),
                reply: Some(reply),
            });
        }
        script.push_back(ExpectedWrite {
            bytes: VariaxRequest::SessionOff.bytes(),
            reply: None,
        });
        // Deliver the competing event after the final span and bridge-off.
        // The bytes already compared equal. Only the observation can revoke
        // the fixture's pending publication at this point.
        let changed = selection.is_some() && input == Input::ChangedAfterReadback;
        script.push_back(ExpectedWrite {
            bytes: RELEASE_LIBRARY_BRIDGE.to_vec(),
            reply: changed.then(|| VariaxRequest::Program(intervening).bytes()),
        });
    }
    script
}

struct Wire<'a> {
    route: RouteClass,
    held: &'a Held,
    command: Option<Command>,
    before_command: Option<Vec<u8>>,
    incoming: VecDeque<Vec<u8>>,
    writes: Vec<Vec<u8>>,
    script: VecDeque<ExpectedWrite>,
    elapsed: Duration,
}

impl Link for Wire<'_> {
    fn path(&self) -> Path {
        Path::VariaxViaPodxt
    }

    fn route_class(&self) -> RouteClass {
        self.route
    }

    fn elapsed(&self) -> Duration {
        self.elapsed
    }

    fn pause(&mut self, duration: Duration) {
        self.elapsed += duration;
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let expected = self.script.pop_front().expect("unexpected device request");
        assert_eq!(bytes, expected.bytes);
        assert!(self.incoming.is_empty(), "request overtook unread input");
        self.writes.push(bytes.to_vec());
        self.incoming.extend(expected.reply);
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.elapsed += wait;
        if let Some(packet) = self.incoming.pop_front() {
            return Ok(Some(packet));
        }
        if let Some(command) = self.command.take() {
            // Start the next held iteration with both work and (in the
            // unproven case) a selector packet already waiting. The idle
            // poll that just ended did not deliver that packet.
            self.incoming.extend(self.before_command.take());
            self.held
                .offer
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .try_send(command)
                .unwrap();
        }
        Ok(None)
    }
}

fn run_case(route: RouteClass, input: Input) {
    // The fake handset supplies the selected slot independently of these
    // identical images. There is no image comparison that distinguishes them.
    let starting = Preset::new(0, 0).unwrap();
    let intervening = Preset::new(0, 1).unwrap();
    let target = Preset::new(0, 2).unwrap();
    assert_ne!(starting, intervening);
    assert_ne!(intervening, target);
    let mut image = [0; PROGRAM_BYTES];
    image[9] = 0x45;
    set_firmware_checksum(&mut image);
    let window = Arc::new(SelectorWindow::default());
    let done = Arc::new(AtomicBool::new(false));
    let (send, result) = mpsc::channel();
    let ordered_admission = input != Input::QueuedWithoutBoundary;
    let command: Command = Box::new({
        let done = done.clone();
        let window = window.clone();
        move |session, stopping| {
            let publication = session.exchange(&AllowAll, &mut Quiet, |session| {
                // The fake supplies this ordering fact; Held and the native
                // transports currently do not. A quiet poll cannot supply it.
                assert!(window.validate(starting).is_ok());
                if !ordered_admission {
                    return Publication::Withheld;
                }
                let checked = recall_saved(
                    session,
                    target,
                    &image,
                    &image,
                    || window.validate(starting),
                    stopping,
                )
                .unwrap();
                let SavedRecall::Verified(actual) = checked else {
                    panic!("the scripted complete image reads should match");
                };
                assert_eq!(*actual, image);

                // The fake also supplies a bounded completion point: the
                // last write can make the conflicting packet readable here,
                // with no further work before publication.
                session.poll(Duration::from_millis(1)).unwrap();
                if window.validate(starting).is_ok() {
                    Publication::Verified
                } else {
                    Publication::Withheld
                }
            });
            send.send(publication).unwrap();
            done.store(true, Ordering::Release);
        }
    });
    let held = Held::default();
    let mut wire = Wire {
        route,
        held: &held,
        command: Some(command),
        before_command: (!ordered_admission).then(|| VariaxRequest::Program(intervening).bytes()),
        incoming: [VariaxRequest::Program(starting).bytes()].into(),
        writes: Vec::new(),
        script: expected_writes(input, target, intervening, &image),
        elapsed: Duration::ZERO,
    };
    let mut quiet = Quiet;
    let mut session = Session::new(&mut wire as &mut dyn Link, &AllowAll, &mut quiet)
        .with_receive_observer(window.as_ref());
    // Establish the independently observed starting slot on this Session.
    session.poll(Duration::from_millis(1)).unwrap();
    assert_eq!(window.validate(starting), Ok(()));
    let followed = Cell::new(false);
    held.serve(
        &mut session,
        &|| done.load(Ordering::Acquire) && (ordered_admission || followed.get()),
        |update| {
            assert_eq!(update, FollowUpdate::ProgramChange(intervening));
            followed.set(true);
        },
    )
    .unwrap();

    assert!(!held.ready());
    assert!(wire.script.is_empty());
    assert!(wire.incoming.is_empty());
    assert_eq!(followed.get(), !ordered_admission);
    assert_eq!(window.validate(starting).is_ok(), input == Input::Ordered);
    let pcs: Vec<_> = wire
        .writes
        .iter()
        .filter(|bytes| bytes[0] == 0xc0)
        .cloned()
        .collect();
    let expected_pcs = if ordered_admission {
        vec![VariaxRequest::Program(target).bytes()]
    } else {
        vec![]
    };
    assert_eq!(pcs, expected_pcs, "{route:?} {input:?}");
    assert_eq!(
        result.try_recv().unwrap(),
        if input == Input::Ordered {
            Publication::Verified
        } else {
            Publication::Withheld
        },
        "{route:?} {input:?}"
    );
}

#[test]
fn held_recall_needs_ordered_selector_evidence_even_for_equal_images() {
    for route in [
        RouteClass::LinuxVariaxViaPodxtUsb,
        RouteClass::MacVariaxViaPodxtUsb,
    ] {
        for input in [
            Input::QueuedWithoutBoundary,
            Input::Ordered,
            Input::ChangedAfterReadback,
        ] {
            run_case(route, input);
        }
    }
}
