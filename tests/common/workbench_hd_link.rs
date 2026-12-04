use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

use line6_devices::{
    family::workbench_hd::PATH,
    gate::{GatePolicy, Operation},
    session::{Link, Path, RouteClass},
};

pub struct FakePolicy;

impl GatePolicy for FakePolicy {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::WorkbenchHdIdentity | Operation::WorkbenchHdPresetSwitch
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Write(Vec<u8>),
    Pause(Duration),
}

pub const IDENTITY: &[u8] = &[0xf0, 0x7e, 0x7f, 6, 1, 0xf7];
pub const SETUP: &[u8] = &[0xf0, 0, 1, 0x0c, 7, 5, 0x2a, 1, 0xf7];
pub const MODEL: &[u8] = &[0xf0, 0, 1, 0x0c, 7, 5, 0x18, 0, 0, 0xf7];

pub struct Fake {
    pub route: RouteClass,
    pub member: u8,
    pub fail_program: Option<u8>,
    pub steps: Rc<RefCell<Vec<Step>>>,
    replies: VecDeque<Vec<u8>>,
    elapsed: Duration,
}

impl Fake {
    pub fn new(route: RouteClass) -> Self {
        Self {
            route,
            member: 5,
            fail_program: None,
            steps: Rc::default(),
            replies: VecDeque::new(),
            elapsed: Duration::ZERO,
        }
    }
}

impl Link for Fake {
    fn path(&self) -> Path {
        PATH
    }

    fn route_class(&self) -> RouteClass {
        self.route
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.steps.borrow_mut().push(Step::Write(bytes.to_vec()));
        match bytes {
            IDENTITY => self.replies.push_back(vec![
                0xf0,
                0x7e,
                0x7f,
                6,
                2,
                0,
                1,
                0x0c,
                7,
                0,
                self.member,
                0,
                b'0',
                b'2',
                b'2',
                b'3',
                0xf7,
            ]),
            MODEL => self
                .replies
                .push_back(vec![0xf0, 0, 1, 0x0c, 7, 5, 1, 0xf7]),
            SETUP => {}
            [0xc0 | 0xcf, program] if Some(*program) == self.fail_program => {
                return Err("Synthetic program send failed.".into());
            }
            [0xc0 | 0xcf, _] => {}
            _ => panic!("unexpected Workbench HD submission {bytes:?}"),
        }
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        let reply = self.replies.pop_front();
        if reply.is_none() {
            self.elapsed += wait;
        }
        Ok(reply)
    }

    fn elapsed(&self) -> Duration {
        self.elapsed
    }

    fn pause(&mut self, duration: Duration) {
        self.steps.borrow_mut().push(Step::Pause(duration));
        self.elapsed += duration;
    }
}
