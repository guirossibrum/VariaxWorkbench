//! Owner-run evidence collection for one checked Spider V30 attachment.

use super::*;

pub(super) fn run(args: &[OsString]) -> Result<(), CommandError> {
    let path = match args {
        [yes, save, path]
            if yes == "--yes"
                && save == "--save-report"
                && !path.is_empty()
                && !path.as_encoded_bytes().starts_with(b"-") =>
        {
            PathBuf::from(path)
        }
        _ => {
            return Err(CommandError::usage(
                WorkbenchCommand::DeviceSpiderDiagnostic.spec().usage(),
            ));
        }
    };
    require_native_devices()?;
    match path.symlink_metadata() {
        Ok(_) => return Err(CommandError::refused("Choose a new report filename.")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(CommandError::refused(error.to_string())),
    }
    run_native(&path)
}

#[cfg(not(all(target_os = "linux", feature = "usb", not(test))))]
fn run_native(_: &std::path::Path) -> Result<(), CommandError> {
    Err(CommandError::refused(
        "This diagnostic requires Linux ALSA MIDI.",
    ))
}

#[cfg(any(test, all(target_os = "linux", feature = "usb")))]
mod capture {
    use crate::hardware_gates::{
        Gate, SPIDER_V30_DIAGNOSTIC_CURRENT_READ_LOCKED, SPIDER_V30_DIAGNOSTIC_IDENTITY_LOCKED,
        SPIDER_V30_DIAGNOSTIC_PASSIVE_LOCKED, run_if_unlocked,
    };
    use line6_devices::{
        family::spider_v::{
            self, BufferedReply, IdentityLink, IdentityResult, Member, ReadError, ReadFailure,
        },
        gate::{GatePolicy, Operation},
        midi::hex,
        session::{Quiet, Stage, observe_boundary},
    };
    use std::{fmt::Write, time::Duration};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Step {
        Passive,
        Identity,
        CurrentBuffer,
    }

    impl Step {
        pub(super) fn label(self) -> &'static str {
            match self {
                Self::Passive => {
                    "Passive listening. Opens MIDI and listens for one second without sending."
                }
                Self::Identity => "Identity. Sends one inquiry asking the amp to identify itself.",
                Self::CurrentBuffer => {
                    "Current preset read. Asks for the working sound without changing or saving it."
                }
            }
        }

        fn admit(self) -> Result<(), String> {
            let locked = match self {
                Self::Passive => SPIDER_V30_DIAGNOSTIC_PASSIVE_LOCKED,
                Self::Identity => SPIDER_V30_DIAGNOSTIC_IDENTITY_LOCKED,
                Self::CurrentBuffer => SPIDER_V30_DIAGNOSTIC_CURRENT_READ_LOCKED,
            };
            if locked {
                return Err("This diagnostic step is disabled in this build.".into());
            }
            run_if_unlocked(Gate::OsDiscovery, || match self {
                Self::Passive => Ok(()),
                Self::Identity => run_if_unlocked(Gate::IdentityRequest, || Ok(())),
                Self::CurrentBuffer => run_if_unlocked(Gate::CurrentSettingsRead, || Ok(())),
            })
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Choice {
        Run,
        Skip,
        Stop,
    }

    struct StepPolicy(Operation);
    impl GatePolicy for StepPolicy {
        fn allows(&self, operation: Operation) -> bool {
            operation == self.0
        }
    }

    struct StepFailure {
        summary: &'static str,
        detail: String,
        recoverable: bool,
    }

    impl StepFailure {
        fn stop(summary: &'static str, detail: String) -> Self {
            Self {
                summary,
                detail,
                recoverable: false,
            }
        }
    }

    const WINDOW: Duration = Duration::from_secs(1);
    const POLL: Duration = Duration::from_millis(20);

    pub(super) fn run<L: IdentityLink>(
        output: &mut String,
        choose: impl FnMut(Step) -> Result<Choice, String>,
        open: impl FnMut() -> Result<L, String>,
        stopping: impl Fn() -> bool,
    ) -> Result<(), String> {
        run_steps(output, choose, open, stopping, Step::admit)
    }

    pub(super) fn run_steps<L: IdentityLink>(
        output: &mut String,
        mut choose: impl FnMut(Step) -> Result<Choice, String>,
        mut open: impl FnMut() -> Result<L, String>,
        stopping: impl Fn() -> bool,
        admit: impl Fn(Step) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut link = None;
        let result = (|| {
            let mut failure = None;
            let mut normal_identity = false;
            for step in [Step::Passive, Step::Identity, Step::CurrentBuffer] {
                writeln!(output, "\n{}", step.label()).unwrap();
                if stopping() {
                    return Err("Stopped by operator.".into());
                }
                let choice = choose(step).inspect_err(|_| {
                    writeln!(output, "Failed: could not read the operator's choice.").unwrap();
                })?;
                match choice {
                    Choice::Stop => return Err("Stopped by operator.".into()),
                    Choice::Skip => {
                        writeln!(output, "Skipped.").unwrap();
                        continue;
                    }
                    Choice::Run => {}
                }
                if let Err(error) = admit(step) {
                    writeln!(output, "Unavailable: {error}").unwrap();
                    failure = Some(error);
                    continue;
                }
                if step == Step::CurrentBuffer && !normal_identity {
                    writeln!(
                        output,
                        "Skipped: a normal Spider V30 identity from this run is required."
                    )
                    .unwrap();
                    continue;
                }
                if link.is_none() {
                    let opened = open().inspect_err(|_| {
                        writeln!(output, "Failed: could not acquire the rig lease or open the verified Spider V30 MIDI attachment. No inquiry was sent.").unwrap();
                    })?;
                    writeln!(
                        output,
                        "Route: {:?}; USB {:04x}:{:04x}",
                        opened.route_class(),
                        opened.usb_id().0,
                        opened.usb_id().1
                    )
                    .unwrap();
                    link = Some(opened);
                }
                let link = link.as_mut().expect("link opened");
                let start = link.elapsed();
                let result = match step {
                    Step::Passive => listen(link, output, &stopping),
                    Step::Identity => {
                        let result = identity(link, output, &stopping);
                        normal_identity = result.is_ok();
                        result
                    }
                    Step::CurrentBuffer => current(link, output, &stopping),
                };
                writeln!(
                    output,
                    "Elapsed: {} ms.",
                    link.elapsed().saturating_sub(start).as_millis()
                )
                .unwrap();
                if let Err(error) = result {
                    writeln!(output, "Failed: {}", error.summary).unwrap();
                    if !error.recoverable {
                        return Err(error.detail);
                    }
                    failure = Some(error.detail);
                }
            }
            failure.map_or(Ok(()), Err)
        })();
        writeln!(output, "\nDrive edit skipped: the effective live Amp and Drive indexes await a reviewed binding.").unwrap();
        if let Some(mut link) = link {
            let release = observe_boundary(link.route_class(), Stage::Release, || {
                link.release_checked()
            });
            writeln!(
                output,
                "Checked release: {}.",
                if release.is_ok() { "passed" } else { "failed" }
            )
            .unwrap();
            if let Err(error) = release {
                writeln!(output, "Failed: MIDI port release could not be confirmed.").unwrap();
                return Err(match result {
                    Ok(()) => error,
                    Err(original) => format!("{original} Release failed: {error}"),
                });
            }
        }
        result
    }

    fn listen(
        link: &mut impl IdentityLink,
        output: &mut String,
        stopping: &impl Fn() -> bool,
    ) -> Result<(), StepFailure> {
        let start = link.elapsed();
        let mut frame = [0; 256];
        let mut count = 0;
        while !stopping() && link.elapsed().saturating_sub(start) < WINDOW {
            match link.read_buffered(&mut frame) {
                Ok(BufferedReply::Received(size)) => {
                    writeln!(
                        output,
                        "Observed {size} unsolicited bytes at {} ms.",
                        link.elapsed().saturating_sub(start).as_millis()
                    )
                    .unwrap();
                    count += 1;
                }
                Ok(BufferedReply::Empty | BufferedReply::Late) => {}
                Err(ReadError::InvalidFrame(detail)) => {
                    return Err(StepFailure {
                        summary: "Malformed passive MIDI input. Identity can still run.",
                        detail,
                        recoverable: true,
                    });
                }
                Err(ReadError::Disconnected) => {
                    return Err(StepFailure::stop(
                        "The MIDI attachment disconnected during passive listening.",
                        "The MIDI attachment disconnected during passive listening.".into(),
                    ));
                }
                Err(ReadError::Transport(detail)) => {
                    return Err(StepFailure::stop(
                        "The MIDI transport failed during passive listening. The run stopped.",
                        detail,
                    ));
                }
            }
            link.pause(POLL);
        }
        writeln!(output, "Passive messages observed: {count}.").unwrap();
        if stopping() {
            Err(StepFailure::stop(
                "Stopped by operator.",
                "Stopped by operator.".into(),
            ))
        } else {
            Ok(())
        }
    }

    fn identity(
        link: &mut impl IdentityLink,
        output: &mut String,
        stopping: &impl Fn() -> bool,
    ) -> Result<(), StepFailure> {
        writeln!(
            output,
            "Inquiry: {}",
            hex(&line6_devices::identity::REQUEST)
        )
        .unwrap();
        let reply = spider_v::observe_identity(
            Member::V30,
            link,
            &StepPolicy(Operation::SpiderV30Identity),
            &mut Quiet,
            stopping,
            |at, frame| {
                // Retain the two identity reply shapes. Unrelated input is
                // reported by length alone, as in the passive step.
                let identity_frame = frame.starts_with(&[0xf0, 0x7e])
                    && frame.get(3..8) == Some(&[6, 2, 0, 1, 12])
                    || frame.starts_with(&[0xf0, 0, 1, 12, 0x22, 0])
                        && frame.get(8..10) == Some(&[6, 2]);
                if identity_frame {
                    writeln!(
                        output,
                        "Identity reply at {} ms: {}",
                        at.as_millis(),
                        hex(frame)
                    )
                    .unwrap();
                } else {
                    writeln!(
                        output,
                        "Other reply at {} ms: {} bytes.",
                        at.as_millis(),
                        frame.len()
                    )
                    .unwrap();
                }
            },
        );
        match reply {
            IdentityResult::Normal { firmware } => {
                writeln!(output, "Spider V30, product 0x220000, normal mode.").unwrap();
                if let Some(firmware) = firmware {
                    writeln!(output, "Unvalidated firmware text: {}", firmware.as_str()).unwrap();
                }
                Ok(())
            }
            other => {
                let summary = match other {
                    IdentityResult::Timeout => {
                        "No valid identity reply arrived before the timeout."
                    }
                    IdentityResult::Stopped => "Stopped by operator.",
                    IdentityResult::Disconnected => {
                        "The MIDI attachment disconnected during identity."
                    }
                    IdentityResult::Transport(_) => "The MIDI transport failed during identity.",
                    IdentityResult::LateReply => {
                        "An identity reply arrived outside the inquiry window."
                    }
                    IdentityResult::UpdaterMode => "The amp reported updater mode.",
                    IdentityResult::UnknownMode => {
                        "The identity reply reported an unsupported mode."
                    }
                    IdentityResult::IncompleteMode => {
                        "The identity reply did not contain complete mode text."
                    }
                    IdentityResult::WrongUsbId { .. } => {
                        "The USB attachment did not match the Spider V30."
                    }
                    IdentityResult::WrongManufacturer => "The reply did not identify Line 6.",
                    IdentityResult::WrongFamily { .. } => {
                        "The reply did not identify the Spider V family."
                    }
                    IdentityResult::WrongSubtype { .. } => {
                        "The reply did not identify the Spider V30 subtype."
                    }
                    IdentityResult::Normal { .. } => unreachable!("normal identity handled above"),
                };
                let detail = match other {
                    IdentityResult::Transport(detail) => detail,
                    _ => summary.into(),
                };
                Err(StepFailure::stop(summary, detail))
            }
        }
    }
    fn current(
        link: &mut impl IdentityLink,
        output: &mut String,
        stopping: &impl Fn() -> bool,
    ) -> Result<(), StepFailure> {
        let policy = StepPolicy(Operation::SpiderV30CurrentRead);
        writeln!(
            output,
            "Request: Parker librarian port 1, command 1 (hello)."
        )
        .unwrap();
        let hello = spider_v::librarian_hello(link, &policy, stopping).map_err(|failure| {
            librarian_failure(
                failure,
                "No complete librarian hello reply arrived before the timeout.",
            )
        })?;
        writeln!(output, "Librarian hello reply (4 bytes): 0x{hello:08x}.").unwrap();

        writeln!(
            output,
            "Request: Parker librarian port 1, command 5 (handshake)."
        )
        .unwrap();
        let handshake =
            spider_v::librarian_handshake(link, &policy, stopping).map_err(|failure| {
                librarian_failure(
                    failure,
                    "No complete librarian handshake reply arrived before the timeout.",
                )
            })?;
        writeln!(
            output,
            "Librarian handshake reply (4 bytes): 0x{handshake:08x}."
        )
        .unwrap();

        writeln!(
            output,
            "Request: Parker librarian port 1, command 0x0b, current index ff ff ff ff."
        )
        .unwrap();
        let reply = spider_v::read_current(link, &policy, stopping).map_err(|failure| {
            librarian_failure(
                failure,
                "No complete current-buffer reply arrived before the timeout.",
            )
        })?;
        writeln!(output, "Librarian status: {}.", reply.status).unwrap();
        writeln!(
            output,
            "Current-buffer body ({} bytes): {}",
            reply.body.len(),
            hex(&reply.body)
        )
        .unwrap();
        if reply.status < 0 {
            let summary = "The amp returned an error status for the read.";
            return Err(StepFailure::stop(summary, summary.into()));
        }
        Ok(())
    }

    fn librarian_failure(failure: ReadFailure, timeout: &'static str) -> StepFailure {
        let summary = match failure {
            ReadFailure::WrongAttachment => "The attachment did not match the Spider V30.",
            ReadFailure::Stopped => "Stopped by operator.",
            ReadFailure::Timeout => timeout,
            ReadFailure::Disconnected => "The MIDI attachment disconnected during the exchange.",
            ReadFailure::Transport(_) => "The MIDI transport failed during the exchange.",
            ReadFailure::InvalidReply => {
                "The librarian reply did not match the expected framing or length."
            }
        };
        let detail = match failure {
            ReadFailure::Transport(detail) => detail,
            _ => summary.into(),
        };
        StepFailure::stop(summary, detail)
    }
}

#[cfg(all(target_os = "linux", feature = "usb", not(test)))]
fn run_native(path: &std::path::Path) -> Result<(), CommandError> {
    use crate::{
        hardware_gates::{Gate, run_if_unlocked},
        session_log::{Endpoint, Operation},
    };
    use line6_devices::{device_lock::DeviceLock, transport::rawmidi::open_spider};
    use std::sync::atomic::Ordering;

    let _cancel = super::native::Cancellation::install()
        .map_err(|error| CommandError::refused(error.detail))?;
    let stopping = || super::native::STOP.load(Ordering::Relaxed);
    let mut lease = None;
    let mut report = format!(
        "Spider V30 diagnostic\n{}\nRevision: {}\n",
        crate::app_title(),
        env!("VARIAX_LOG_REVISION")
    );
    let _log = crate::session_log::start(crate::output_paths::log());
    let trace = Operation::begin(Endpoint::Workbench);
    let result = trace.observe_device(|| {
        capture::run(
            &mut report,
            |step| {
                eprintln!("{} Press Enter to run or s to skip.", step.label());
                prompt(&stopping)
            },
            || {
                run_if_unlocked(Gate::OsDiscovery, || {
                    lease = Some(DeviceLock::acquire().map_err(|error| error.to_string())?);
                    open_spider(line6_devices::family::spider_v::Member::V30, stopping)
                })
            },
            stopping,
        )
    });
    trace.finished(result.is_ok());
    let _lease = lease;
    match &result {
        Ok(()) => writeln!(report, "\nFinished.").unwrap(),
        Err(_)
            if stopping() || matches!(&result, Err(error) if error == "Stopped by operator.") =>
        {
            writeln!(report, "\nStopped by operator.").unwrap();
        }
        Err(_) => writeln!(
            report,
            "\nEnded before all selected steps passed. See the terminal error."
        )
        .unwrap(),
    }
    crate::shared::document::save_new(path, report.as_bytes())
        .map_err(|error| CommandError::new(Status::Failed, error))?;
    outputln!("Report saved to {}", path.display())?;
    result.map_err(|error| {
        if stopping() || error == "Stopped by operator." {
            CommandError::cancelled(error)
        } else {
            CommandError::new(Status::Incomplete, error)
        }
    })
}

#[cfg(all(target_os = "linux", feature = "usb", not(test)))]
fn prompt(stopping: &impl Fn() -> bool) -> Result<capture::Choice, String> {
    use capture::Choice;
    use std::io;

    loop {
        let mut answer = Vec::new();
        while !stopping() {
            let mut fd = libc::pollfd {
                fd: libc::STDIN_FILENO,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: poll receives one initialized descriptor with a bounded timeout.
            let ready = unsafe { libc::poll(&mut fd, 1, 50) };
            if ready == 0 {
                continue;
            }
            let mut byte = 0u8;
            // SAFETY: the one-byte buffer is writable for the specified length.
            let count = if ready > 0 {
                unsafe { libc::read(fd.fd, (&mut byte as *mut u8).cast(), 1) }
            } else {
                -1
            };
            if count < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(format!("Cannot read the diagnostic choice: {error}"));
            }
            if count == 0 {
                return Ok(Choice::Stop);
            }
            if byte == b'\n' {
                break;
            }
            if answer.len() < 32 {
                answer.push(byte);
            }
        }
        if stopping() {
            return Ok(Choice::Stop);
        }
        match String::from_utf8_lossy(&answer).trim() {
            "" => return Ok(Choice::Run),
            "s" => return Ok(Choice::Skip),
            _ => eprintln!("Press Enter to run or s to skip."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::capture::{self, Choice, Step};
    use line6_devices::{
        family::spider_v::{BufferedReply, IDENTITY_PATH, IdentityLink, ReadError, USB_ID},
        session::{Link, Path, RouteClass},
    };
    use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

    #[derive(Default)]
    struct Events {
        writes: Vec<Vec<u8>>,
        released: bool,
    }

    struct Fake {
        events: Rc<RefCell<Events>>,
        elapsed: Duration,
        input: VecDeque<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
        hello_reply: VecDeque<Vec<u8>>,
        handshake_reply: VecDeque<Vec<u8>>,
        current_reply: VecDeque<Vec<u8>>,
        read_error: Option<ReadError>,
        release_fails: bool,
    }

    impl Link for Fake {
        fn path(&self) -> Path {
            IDENTITY_PATH
        }
        fn route_class(&self) -> RouteClass {
            RouteClass::LinuxSpiderV30RawMidi
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            let mut events = self.events.borrow_mut();
            self.input = match events.writes.as_slice() {
                [] => {
                    assert_eq!(bytes, line6_devices::identity::REQUEST);
                    std::mem::take(&mut self.replies)
                }
                [_] if !self.hello_reply.is_empty() => {
                    assert_eq!(
                        bytes,
                        [
                            0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 0, 0, 0, 7, 0, 1, 0, 0, 0, 0, 0, 0,
                            0, 0, 0, 0, 0, 0, 0, 0, 0xf7,
                        ]
                    );
                    std::mem::take(&mut self.hello_reply)
                }
                [_, _] => {
                    assert_eq!(
                        bytes,
                        [
                            0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 0, 0, 0, 7, 0, 5, 0, 0, 0, 0, 0, 0,
                            0, 0, 0, 0, 0, 0, 0, 0, 0xf7,
                        ]
                    );
                    std::mem::take(&mut self.handshake_reply)
                }
                [_, _, _] if !self.current_reply.is_empty() => {
                    assert_eq!(
                        bytes,
                        [
                            0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 0, 0, 0, 11, 0, 0x0b, 0, 0, 0, 4, 0,
                            0, 0x3c, 0, 0x7f, 0x7f, 0x7f, 0x7f, 0, 0, 0xf7
                        ]
                    );
                    std::mem::take(&mut self.current_reply)
                }
                _ => panic!("unexpected diagnostic write"),
            };
            events.writes.push(bytes.to_vec());
            Ok(())
        }
        fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            panic!("uses timestamped buffered input")
        }
        fn elapsed(&self) -> Duration {
            self.elapsed
        }
        fn pause(&mut self, duration: Duration) {
            self.elapsed += duration;
        }
    }

    impl IdentityLink for Fake {
        fn usb_id(&self) -> (u16, u16) {
            USB_ID
        }
        fn read_buffered(&mut self, buffer: &mut [u8]) -> Result<BufferedReply, ReadError> {
            if let Some(error) = self.read_error.take() {
                return Err(error);
            }
            let Some(bytes) = self.input.pop_front() else {
                return Ok(BufferedReply::Empty);
            };
            buffer[..bytes.len()].copy_from_slice(&bytes);
            Ok(BufferedReply::Received(bytes.len()))
        }
        fn release_checked(&mut self) -> Result<(), String> {
            self.events.borrow_mut().released = true;
            if self.release_fails {
                Err("Fixture close failed for /private/port".into())
            } else {
                Ok(())
            }
        }
    }

    fn fake(events: Rc<RefCell<Events>>) -> Fake {
        let first = [0xf0, 0x7e, 0, 6, 2, 0, 1, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0xf7];
        let mut detail = vec![0xf0, 0, 1, 12, 0x22, 0, 0, 0, 6, 2, b'X', 0];
        detail.resize(22, 0);
        detail.extend_from_slice(b"main\0\xf7");
        Fake {
            events,
            elapsed: Duration::ZERO,
            input: [vec![0xb0, 1, 2]].into(),
            replies: [first.to_vec(), detail].into(),
            hello_reply: VecDeque::new(),
            handshake_reply: VecDeque::new(),
            current_reply: VecDeque::new(),
            read_error: None,
            release_fails: false,
        }
    }

    #[test]
    fn orders_passive_before_single_inquiry_and_reports_both_replies() {
        let events = Rc::new(RefCell::new(Events::default()));
        let mut output = String::new();
        capture::run_steps(
            &mut output,
            |step| {
                if step == Step::CurrentBuffer {
                    return Ok(Choice::Skip);
                }
                assert!(events.borrow().writes.is_empty(), "{step:?}");
                Ok(Choice::Run)
            },
            || Ok(fake(events.clone())),
            || false,
            |_| Ok(()),
        )
        .unwrap();
        let events = events.borrow();
        assert_eq!(events.writes, [line6_devices::identity::REQUEST]);
        assert!(events.released);
        let passive = output.find("Observed 3 unsolicited bytes").unwrap();
        let inquiry = output.find("Inquiry: f0 7e 7f 06 01 f7").unwrap();
        assert!(passive < inquiry);
        assert_eq!(output.matches("Identity reply at").count(), 2);
        assert!(output.contains("6d 61 69 6e 00 f7"));
        assert!(output.contains("product 0x220000, normal mode"));
        assert!(output.contains("Checked release: passed"));
        assert!(!output.contains("b0 01 02"));
    }

    #[test]
    fn skips_and_stops_without_sending_and_releases_the_link() {
        let events = Rc::new(RefCell::new(Events::default()));
        let mut output = String::new();
        let result = capture::run_steps(
            &mut output,
            |step| {
                Ok(if step == Step::Passive {
                    Choice::Run
                } else {
                    Choice::Stop
                })
            },
            || Ok(fake(events.clone())),
            || false,
            |_| Ok(()),
        );
        assert_eq!(result.unwrap_err(), "Stopped by operator.");
        assert!(events.borrow().writes.is_empty());
        assert!(events.borrow().released);

        let mut output = String::new();
        capture::run_steps::<Fake>(
            &mut output,
            |_| Ok(Choice::Skip),
            || panic!("both steps skipped"),
            || false,
            |_| panic!("no skipped step is admitted"),
        )
        .unwrap();
        assert_eq!(output.matches("Skipped.").count(), 3);
    }

    #[test]
    fn passive_framing_error_continues_but_transport_failure_stops() {
        for (error, expected, sends) in [
            (
                ReadError::InvalidFrame("/private/frame".into()),
                "Malformed passive MIDI input",
                1,
            ),
            (
                ReadError::Transport("/private/port".into()),
                "The MIDI transport failed during passive listening",
                0,
            ),
            (
                ReadError::Disconnected,
                "The MIDI attachment disconnected during passive listening",
                0,
            ),
        ] {
            let events = Rc::new(RefCell::new(Events::default()));
            let mut output = String::new();
            let mut error = Some(error);
            let result = capture::run_steps(
                &mut output,
                |step| {
                    Ok(if step == Step::CurrentBuffer {
                        Choice::Skip
                    } else {
                        Choice::Run
                    })
                },
                || {
                    Ok(Fake {
                        read_error: error.take(),
                        ..fake(events.clone())
                    })
                },
                || false,
                |_| Ok(()),
            );
            assert!(result.is_err());
            assert!(output.contains(expected), "{output}");
            assert!(!output.contains("/private/"));
            assert_eq!(events.borrow().writes.len(), sends);
            assert!(events.borrow().released);
        }
    }

    #[test]
    fn report_distinguishes_identity_timeout_wrong_mode_and_checked_release_failure() {
        for (reply, expected) in [
            (None, "No valid identity reply arrived before the timeout"),
            (
                Some(b"updater\0\xf7".as_slice()),
                "The amp reported updater mode",
            ),
        ] {
            let events = Rc::new(RefCell::new(Events::default()));
            let mut output = String::new();
            let result = capture::run_steps(
                &mut output,
                |_| Ok(Choice::Run),
                || {
                    let mut link = fake(events.clone());
                    link.release_fails = true;
                    if let Some(reply) = reply {
                        link.replies[1].truncate(22);
                        link.replies[1].extend_from_slice(reply);
                    } else {
                        link.replies.clear();
                    }
                    Ok(link)
                },
                || false,
                |_| Ok(()),
            );
            assert!(result.is_err());
            assert!(events.borrow().released);
            assert!(output.contains(expected), "{output}");
            assert!(output.contains("MIDI port release could not be confirmed"));
            assert!(!output.contains("/private/"));
        }
    }

    #[test]
    fn acquisition_failure_is_saved_without_its_private_path() {
        let mut output = String::new();
        let result = capture::run_steps::<Fake>(
            &mut output,
            |_| Ok(Choice::Run),
            || Err("MIDI port /private/port could not be opened".into()),
            || false,
            |_| Ok(()),
        );
        assert!(result.unwrap_err().contains("/private/port"));
        assert!(output.contains(
            "could not acquire the rig lease or open the verified Spider V30 MIDI attachment"
        ));
        assert!(!output.contains("/private/"));
        assert!(!output.contains(Step::Identity.label()));
    }
    #[test]
    fn current_buffer_requires_identity_and_records_all_librarian_replies() {
        for verify_identity in [false, true] {
            let events = Rc::new(RefCell::new(Events::default()));
            let mut output = String::new();
            capture::run(
                &mut output,
                |step| {
                    Ok(if step == Step::Identity && !verify_identity {
                        Choice::Skip
                    } else {
                        Choice::Run
                    })
                },
                || {
                    let mut link = fake(events.clone());
                    // Both reply words have the high bit set.
                    link.hello_reply.push_back(vec![
                        0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 8, 0, 0, 11, 0, 1, 0, 0, 0, 4, 0, 0,
                        0x3c, 0, 0x7a, 0x7f, 0x7f, 0x7f, 0, 0, 0xf7,
                    ]);
                    link.handshake_reply.push_back(vec![
                        0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 9, 0, 0, 11, 0, 1, 0, 0, 0, 4, 0, 0,
                        0x04, 0, 1, 0, 0, 0, 0, 0, 0xf7,
                    ]);
                    link.current_reply.push_back(vec![
                        0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 9, 0, 0, 12, 0, 1, 0, 0, 0, 5, 0, 0,
                        0x02, 0, 2, 0, 0, 0, 3, 0, 0xf7,
                    ]);
                    Ok(link)
                },
                || false,
            )
            .unwrap();
            assert_eq!(
                events.borrow().writes.len(),
                if verify_identity { 4 } else { 0 }
            );
            assert!(events.borrow().released);
            assert_eq!(
                output.contains("Current-buffer body (1 bytes): 83"),
                verify_identity
            );
            assert_eq!(
                output.contains(concat!(
                    "Request: Parker librarian port 1, command 1 (hello).\n",
                    "Librarian hello reply (4 bytes): 0xfffffffa.\n",
                    "Request: Parker librarian port 1, command 5 (handshake).\n",
                    "Librarian handshake reply (4 bytes): 0x80000001.\n",
                    "Request: Parker librarian port 1, command 0x0b, current index ff ff ff ff.\n",
                )),
                verify_identity
            );
            assert_eq!(output.contains("Librarian status: 2."), verify_identity);
            assert!(output.contains("Drive edit skipped"));
        }
    }

    #[test]
    fn missing_librarian_handshake_reply_skips_current_buffer_read() {
        let events = Rc::new(RefCell::new(Events::default()));
        let mut output = String::new();
        let result = capture::run(
            &mut output,
            |_| Ok(Choice::Run),
            || {
                let mut link = fake(events.clone());
                link.hello_reply.push_back(vec![
                    0xf0, 0, 1, 12, 0x22, 0, 0x4d, 1, 8, 0, 0, 11, 0, 1, 0, 0, 0, 4, 0, 0, 0x3c, 0,
                    0x7a, 0x7f, 0x7f, 0x7f, 0, 0, 0xf7,
                ]);
                Ok(link)
            },
            || false,
        );
        assert_eq!(
            result.unwrap_err(),
            "No complete librarian handshake reply arrived before the timeout."
        );
        assert!(output.contains("Librarian hello reply (4 bytes): 0xfffffffa."));
        assert!(output.contains("command 5 (handshake)"));
        assert!(!output.contains("Librarian handshake reply (4 bytes)"));
        assert!(!output.contains("command 0x0b"));
        assert_eq!(events.borrow().writes.len(), 3);
        assert!(events.borrow().released);
    }
}
