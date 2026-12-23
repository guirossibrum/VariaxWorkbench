use super::*;
use crate::cli_device::workflow::{Backend, Failure, checked_link};
use line6_devices::session::{Link, Path};
use std::{cell::Cell, collections::VecDeque, time::Duration};

struct Fake {
    route: RouteClass,
    releases: Cell<u8>,
    responding: bool,
    fail_release: bool,
}

impl Backend for Fake {
    type Lease = ();

    fn begin(&self) -> Result<(), Failure> {
        Ok(())
    }

    fn stopping(&self) -> bool {
        false
    }

    fn with_link<T>(
        &self,
        _: &(),
        _: &Location,
        profile: ProductProfile,
        trace: &Operation,
        read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        assert_eq!(profile, ProductProfile::Variax600);
        let mut packets = VecDeque::new();
        if self.responding {
            let mut identity = crate::identity_stage::guitar_reply();
            identity[10] = 0;
            packets.push_back((5, identity[..8].to_vec()));
            packets.push_back((9, identity[8..].to_vec()));
            packets.push_back((34, vec![0xfe]));
        }
        checked_link(
            Wire {
                route: self.route,
                now: Duration::ZERO,
                sent: 0,
                packets,
            },
            trace,
            read,
            |link| {
                self.releases.set(self.releases.get() + 1);
                assert_eq!(link.sent, 1);
                if self.fail_release {
                    Err("fixture release failure".into())
                } else {
                    Ok(())
                }
            },
        )
    }
}

struct Wire {
    route: RouteClass,
    now: Duration,
    sent: u8,
    packets: VecDeque<(u64, Vec<u8>)>,
}

impl Link for Wire {
    fn path(&self) -> Path {
        Path::VariaxViaPodxt
    }

    fn route_class(&self) -> RouteClass {
        self.route
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        assert_eq!(bytes, line6_devices::identity::REQUEST);
        self.sent += 1;
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        let deadline = self.now + wait;
        if self
            .packets
            .front()
            .is_some_and(|(ms, _)| Duration::from_millis(*ms) <= deadline)
        {
            let (ms, bytes) = self.packets.pop_front().unwrap();
            self.now = Duration::from_millis(ms);
            Ok(Some(bytes))
        } else {
            self.now = deadline;
            Ok(None)
        }
    }

    fn elapsed(&self) -> Duration {
        self.now
    }

    fn pause(&mut self, duration: Duration) {
        self.now += duration;
    }
}

fn capture(fake: &Fake) -> (Vec<Row>, Result<(), CommandError>) {
    let trace = Operation::begin(Endpoint::Variax);
    let standalone = fake.route.is_variax_usb_interface();
    report(&trace, |row| {
        workflow::connect_test::capture(
            None,
            &trace,
            || {
                Ok(vec![Bridge {
                    id: "private-unit-path".into(),
                    standalone_variax: standalone,
                    location: Some(Location {
                        standalone_variax: standalone,
                        path: "private-device-path".into(),
                        address: 2,
                    }),
                    detail: None,
                }])
            },
            fake,
            row,
        )
        .map_err(|failure| CommandError::new(failure.state.status(), failure.detail))
    })
}

#[test]
fn connect_test_sends_only_identity_and_exports_host_receive_timings() {
    for route in [
        RouteClass::LinuxVariaxViaPodxtUsb,
        RouteClass::WindowsVariaxUsbInterface,
    ] {
        let fake = Fake {
            route,
            releases: Cell::new(0),
            responding: true,
            fail_release: false,
        };
        let (rows, result) = capture(&fake);
        result.unwrap();
        assert_eq!(fake.releases.get(), 1);
        let jsonl = String::from_utf8(json_lines(&rows).unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = jsonl
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), 22);
        assert_eq!(rows[1]["elapsed_us"], 5000);
        assert!(rows[1]["since_previous_us"].is_null());
        assert_eq!(rows[2]["since_previous_us"], 0);
        assert_eq!(rows[9]["since_previous_us"], 4000);
        assert_eq!(rows[18]["byte"], 0xfe);
        assert_eq!(rows[19]["answered"], true);
        assert_eq!(rows[19]["firmware"], "3.10");
        assert_eq!(rows[20]["duration_us"], 25000);
        assert_eq!(rows[20]["at_least"], false);
        assert_eq!(rows[21]["outcome"], "ok");
        assert!(!jsonl.contains("private-"));
    }
}

#[test]
fn silence_and_release_failure_keep_a_shareable_partial_report() {
    for (responding, fail_release, expected) in [
        (false, false, Status::Incomplete),
        (true, true, Status::Failed),
    ] {
        let fake = Fake {
            route: RouteClass::LinuxVariaxViaPodxtUsb,
            releases: Cell::new(0),
            responding,
            fail_release,
        };
        let (rows, result) = capture(&fake);
        assert_eq!(result.unwrap_err().status, expected);
        assert_eq!(fake.releases.get(), 1);
        assert!(matches!(rows.last(), Some(Row::Result { outcome, .. }) if *outcome == expected));
        let text = plain_text(&rows);
        assert!(text.contains("Upload behavior was not measured."));
        assert!(!text.contains("private-"));
        assert_eq!(text.contains("No complete identity reply."), !responding);
    }
}

#[test]
fn connect_test_requires_consent_and_an_explicit_report_file() {
    let args = |values: &[&str]| values.iter().map(OsString::from).collect::<Vec<_>>();
    for (values, expected) in [
        (&["--save-report", "report.jsonl"][..], Status::Refused),
        (&["--yes"][..], Status::Usage),
        (
            &["--yes", "--save-report", "report.jsonl", "--confirm"][..],
            Status::Usage,
        ),
    ] {
        assert!(matches!(parse(&args(values)), Err(error) if error.status == expected));
    }
    assert!(parse(&args(&["--yes", "--save-report", "report.jsonl"])).is_ok());
}
