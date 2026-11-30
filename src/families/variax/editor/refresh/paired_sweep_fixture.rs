//! A synthetic interface 1 for the checked and startup library wire paths.
use line6_devices::{
    family::variax::{BANKS, Preset, VariaxRequest},
    session::{Link, Path, Request, RouteClass, Stage, observe_boundary},
};
use std::time::Duration;

const ORIGINAL: u8 = 85;

pub(super) struct Input {
    route: RouteClass,
    preset: u8,
    identities: usize,
    miss: bool,
    starting_name_matches: Option<&'static [u8]>,
    expected_return: u8,
    fail_return: bool,
    programs: Vec<u8>,
    banks: usize,
    reply: Option<Vec<u8>>,
    elapsed: Duration,
    session: bool,
    dsp_commands: Vec<bool>,
    dsp_terminator_pending: bool,
    relay: bool,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            route: RouteClass::LinuxVariaxViaPodxtUsb,
            preset: ORIGINAL,
            identities: 0,
            miss: false,
            starting_name_matches: None,
            expected_return: ORIGINAL,
            fail_return: false,
            programs: Vec::new(),
            banks: 0,
            reply: None,
            elapsed: Duration::ZERO,
            session: false,
            dsp_commands: Vec::new(),
            dsp_terminator_pending: false,
            relay: false,
        }
    }
}

impl Input {
    pub(super) fn new(miss: bool, route: RouteClass) -> Self {
        Self {
            miss,
            route,
            ..Self::default()
        }
    }

    pub(super) fn edited(matches: &'static [u8], expected_return: u8, fail_return: bool) -> Self {
        Self {
            starting_name_matches: Some(matches),
            expected_return,
            fail_return,
            ..Self::default()
        }
    }

    pub(super) fn finish(self, stats: impl FnOnce(usize, usize, usize)) -> Option<String> {
        observe_boundary(self.route, Stage::Release, || {
            assert!(
                !self.relay && !self.session,
                "interface 1 must finish protocol cleanup"
            );
            if self.miss {
                assert_eq!(self.identities, 2);
                assert!(self.programs.is_empty() && self.banks == 0);
                assert!(self.dsp_commands.is_empty());
            }
            stats(self.identities, self.programs.len(), self.banks);
            if self.banks == BANKS.len() {
                let expected: Vec<_> = Preset::all()
                    .map(Preset::program_number)
                    .chain([self.expected_return])
                    .collect();
                assert_eq!(self.programs, expected);
                assert_eq!(self.dsp_commands, [true, false]);
                if !self.fail_return {
                    assert_eq!(self.preset, self.expected_return);
                }
                assert!(self.reply.is_none(), "all read replies must be consumed");
            }
            Ok(())
        })
        .err()
    }

    fn metadata(&self, second: bool) -> Vec<u8> {
        let mut raw = [0; 96];
        if second {
            raw[95] = self.preset;
            if self.starting_name_matches.is_some() && self.programs.is_empty() {
                raw[95] = 0x7f;
            }
        } else {
            let name = match self.starting_name_matches {
                Some(matches) if self.programs.is_empty() || matches.contains(&self.preset) => {
                    "Edited model".to_owned()
                }
                _ => format!("Preset {}", self.preset),
            };
            raw[..name.len()].copy_from_slice(name.as_bytes());
        }
        let mut reply = vec![0xf0, 0, 1, 0x0c, 7, 4, 0x3c];
        for word in raw.as_chunks::<3>().0 {
            let value = u32::from_be_bytes([0, word[0], word[1], word[2]]);
            reply.extend((0..6).map(|nibble| ((value >> (nibble * 4)) & 15) as u8));
        }
        reply.push(0xf7);
        reply
    }
}

impl Link for Input {
    fn path(&self) -> Path {
        Path::VariaxViaPodxt
    }

    fn route_class(&self) -> RouteClass {
        self.route
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        assert!(
            self.reply.is_none(),
            "receive the previous reply before writing"
        );
        match bytes {
            bytes if bytes == VariaxRequest::Identity.bytes() => {
                self.identities += 1;
                let reply = variax_workbench::identity_stage::guitar_reply();
                self.reply = Some(match (self.miss, self.identities) {
                    (true, 1) => reply[6..].to_vec(),
                    (true, 2) => reply[..6].to_vec(),
                    _ => reply,
                });
            }
            bytes if bytes == VariaxRequest::SessionOn.bytes() => self.session = true,
            bytes if bytes == VariaxRequest::SessionOff.bytes() => self.session = false,
            bytes if bytes == VariaxRequest::Metadata1.bytes() => {
                self.reply = Some(self.metadata(false))
            }
            bytes if bytes == VariaxRequest::Metadata2.bytes() => {
                self.reply = Some(self.metadata(true))
            }
            [0xf0, 0, 1, 0x0c, 3, 0x23, state @ (0 | 1), 0xf7] => self.relay = *state == 1,
            [0xc0, program] => {
                assert!(self.relay && self.session);
                let expected_dsp = if self.banks == BANKS.len() {
                    &[true, false][..]
                } else {
                    &[true][..]
                };
                assert_eq!(self.dsp_commands, expected_dsp);
                assert!(!self.dsp_terminator_pending);
                self.programs.push(*program);
                if self.fail_return && self.banks == BANKS.len() {
                    return Err("Synthetic preset selection failure.".into());
                }
                self.preset = *program;
            }
            [0xf0, 0, 1, 0x0c, 7, 0] | [0x6d] => {}
            [0x4c, bypass @ (0 | 1)] => {
                assert!(self.relay && self.session);
                assert!(!self.dsp_terminator_pending);
                if *bypass == 1 {
                    assert!(self.programs.is_empty());
                }
                self.dsp_commands.push(*bypass == 1);
                self.dsp_terminator_pending = true;
            }
            [0xf7] if std::mem::take(&mut self.dsp_terminator_pending) => {}
            [0xf7] => {
                let mut reply = vec![0xf0, 0, 1, 0x0c, 7, 4, 0x6d];
                reply.extend(BANKS[self.banks].as_bytes());
                reply.resize(25, 0);
                reply.push(0xf7);
                self.reply = Some(reply);
                self.banks += 1;
            }
            _ => panic!("unexpected interface-1 sweep output {bytes:?}"),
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

    fn pause(&mut self, duration: Duration) {
        self.elapsed += duration;
    }
}
