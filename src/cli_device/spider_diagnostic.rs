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
        Gate, SPIDER_V30_DIAGNOSTIC_IDENTITY_LOCKED, SPIDER_V30_DIAGNOSTIC_PASSIVE_LOCKED,
        run_if_unlocked,
    };
    use line6_devices::{
        family::spider_v::{self, BufferedReply, IdentityLink, IdentityResult, Member},
        gate::{GatePolicy, Operation},
        midi::hex,
        session::{Quiet, Stage, observe_boundary},
    };
    use std::{fmt::Write, time::Duration};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Step {
        Passive,
        Identity,
    }

    impl Step {
        pub(super) fn label(self) -> &'static str {
            match self {
                Self::Passive => {
                    "Passive listening. Opens MIDI and listens for one second without sending."
                }
                Self::Identity => "Identity. Sends one inquiry asking the amp to identify itself.",
            }
        }

        fn admit(self) -> Result<(), String> {
            let locked = match self {
                Self::Passive => SPIDER_V30_DIAGNOSTIC_PASSIVE_LOCKED,
                Self::Identity => SPIDER_V30_DIAGNOSTIC_IDENTITY_LOCKED,
            };
            if locked {
                return Err("This diagnostic step is disabled in this build.".into());
            }
            run_if_unlocked(Gate::OsDiscovery, || match self {
                Self::Passive => Ok(()),
                Self::Identity => run_if_unlocked(Gate::IdentityRequest, || Ok(())),
            })
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Choice {
        Run,
        Skip,
        Stop,
    }

    struct IdentityOnly;
    impl GatePolicy for IdentityOnly {
        fn allows(&self, operation: Operation) -> bool {
            operation == Operation::SpiderV30Identity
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
            for step in [Step::Passive, Step::Identity] {
                writeln!(output, "\n{}", step.label()).unwrap();
                if stopping() {
                    return Err("Stopped by operator.".into());
                }
                match choose(step)? {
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
                if link.is_none() {
                    let opened = open()?;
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
                    Step::Identity => identity(link, output, &stopping),
                };
                writeln!(
                    output,
                    "Elapsed: {} ms.",
                    link.elapsed().saturating_sub(start).as_millis()
                )
                .unwrap();
                result?;
            }
            failure.map_or(Ok(()), Err)
        })();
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
    ) -> Result<(), String> {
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
                Err(error) => return Err(format!("Passive MIDI input failed: {error:?}")),
            }
            link.pause(POLL);
        }
        writeln!(output, "Passive messages observed: {count}.").unwrap();
        if stopping() {
            Err("Stopped by operator.".into())
        } else {
            Ok(())
        }
    }

    fn identity(
        link: &mut impl IdentityLink,
        output: &mut String,
        stopping: &impl Fn() -> bool,
    ) -> Result<(), String> {
        writeln!(
            output,
            "Inquiry: {}",
            hex(&line6_devices::identity::REQUEST)
        )
        .unwrap();
        let reply = spider_v::observe_identity(
            Member::V30,
            link,
            &IdentityOnly,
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
            IdentityResult::Stopped => Err("Stopped by operator.".into()),
            other => Err(format!("Identity did not verify: {other:?}.")),
        }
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
    }

    impl Link for Fake {
        fn path(&self) -> Path {
            IDENTITY_PATH
        }
        fn route_class(&self) -> RouteClass {
            RouteClass::LinuxSpiderV30RawMidi
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            assert!(self.events.borrow().writes.is_empty());
            self.events.borrow_mut().writes.push(bytes.to_vec());
            self.input = std::mem::take(&mut self.replies);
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
            let Some(bytes) = self.input.pop_front() else {
                return Ok(BufferedReply::Empty);
            };
            buffer[..bytes.len()].copy_from_slice(&bytes);
            Ok(BufferedReply::Received(bytes.len()))
        }
        fn release_checked(&mut self) -> Result<(), String> {
            self.events.borrow_mut().released = true;
            Ok(())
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
        }
    }

    #[test]
    fn orders_passive_before_single_inquiry_and_reports_both_replies() {
        let events = Rc::new(RefCell::new(Events::default()));
        let mut output = String::new();
        capture::run_steps(
            &mut output,
            |step| {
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
        assert_eq!(output.matches("Skipped.").count(), 2);
    }

    #[test]
    fn closed_paths_refuse_before_open() {
        let mut output = String::new();
        let result = capture::run::<Fake>(
            &mut output,
            |_| Ok(Choice::Run),
            || panic!("closed paths must not open"),
            || false,
        );
        assert!(result.is_err());
        assert_eq!(output.matches("disabled in this build").count(), 2);
    }
}
