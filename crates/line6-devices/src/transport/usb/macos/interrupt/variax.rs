//! Scoped, ordered ingress for the Variax relay on PODxt Live interface 1.

use super::transfer::Transfer;
use super::{Completion, Status};
use crate::device_lock::DeviceLock;
use crate::session::{Boundary, Outcome, RouteClass, Stage, observe_boundary, record_boundary};
use crate::transport::InterfaceSpec;
use rusb::{DeviceHandle, GlobalContext, UsbContext, ffi};
use std::{
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};

const EVENT_SLICE: Duration = Duration::from_millis(2);
const DRAIN_BUDGET: Duration = Duration::from_secs(1);

pub(in crate::transport::usb) struct VariaxInput {
    pending: Option<Transfer>,
    spec: InterfaceSpec,
    route: RouteClass,
    handle: Arc<DeviceHandle<GlobalContext>>,
    // Keep the exact locked file description if a callback fails to retire.
    lease: Stdio,
}

impl VariaxInput {
    pub(in crate::transport::usb) fn new(
        handle: &Arc<DeviceHandle<GlobalContext>>,
        rig: &DeviceLock,
        spec: InterfaceSpec,
        route: RouteClass,
    ) -> Result<Self, String> {
        Ok(Self {
            pending: None,
            spec,
            route,
            handle: Arc::clone(handle),
            lease: rig
                .child_stdin()
                .map_err(|error| format!("Retain Variax USB rig lock: {error}"))?,
        })
    }

    pub(in crate::transport::usb) fn arm(&mut self) -> Result<(), String> {
        if self.pending.is_none() {
            self.submit(Boundary::InterruptSubmit)?;
        }
        Ok(())
    }

    fn submit(&mut self, boundary: Boundary) -> Result<(), String> {
        observe_boundary(self.route, Stage::Boundary(boundary), || {
            let mut transfer = Transfer::new(0, self.spec.packet)?;
            transfer.submit(&self.handle, self.spec.endpoint_in)?;
            self.pending = Some(transfer);
            Ok(())
        })
    }

    pub(in crate::transport::usb) fn read(
        &mut self,
        wait: Duration,
    ) -> Result<Option<Vec<u8>>, String> {
        self.arm()?;
        let Some(completion) = self.wait(wait)? else {
            // A software polling deadline never aborts the native pipe.
            return Ok(None);
        };
        let Completion {
            status,
            actual,
            mut buffer,
            ..
        } = completion;
        if status != Status::Completed {
            return Err(format!("Variax USB interrupt IN ended ({status:?})."));
        }
        let count = actual
            .filter(|&count| count <= buffer.len())
            .ok_or("Invalid Variax USB interrupt IN byte count.")?;
        buffer.truncate(count);
        self.submit(Boundary::InterruptRearm)?;
        Ok(Some(buffer))
    }

    fn wait(&mut self, budget: Duration) -> Result<Option<Completion>, String> {
        let start = Instant::now();
        loop {
            let transfer = self.pending.as_ref().expect("armed USB receive");
            if let Some((status, actual)) = transfer.take_terminal() {
                let transfer = self.pending.take().expect("completed USB receive");
                return Ok(Some(transfer.into_completion(status, actual)));
            }
            let left = budget.saturating_sub(start.elapsed());
            if left.is_zero() {
                return Ok(None);
            }
            match self
                .handle
                .context()
                .handle_events(Some(left.min(EVENT_SLICE)))
            {
                Ok(()) | Err(rusb::Error::Interrupted) => {}
                Err(error) => return Err(format!("Wait for Variax USB interrupt IN: {error}")),
            }
        }
    }

    pub(in crate::transport::usb) fn finish(mut self) -> Result<(), String> {
        if let Some(transfer) = &self.pending {
            // A successful cancel or a completed-transfer race still requires
            // the terminal callback before the interface can be released.
            let _ = observe_boundary(
                self.route,
                Stage::Boundary(Boundary::InterruptCancel),
                || {
                    let result = transfer.cancel();
                    match result {
                        ffi::constants::LIBUSB_SUCCESS | ffi::constants::LIBUSB_ERROR_NOT_FOUND => {
                            Ok(())
                        }
                        error => Err(error),
                    }
                },
            );
            let drained = observe_boundary(
                self.route,
                Stage::Boundary(Boundary::InterruptDrain),
                || {
                    self.wait(DRAIN_BUDGET)?
                        .ok_or_else(|| "Variax USB interrupt cancellation timed out.".to_string())
                },
            );
            if drained.is_err() {
                record_boundary(
                    self.route,
                    Stage::Boundary(Boundary::InterruptQuarantine),
                    Outcome::Quarantined,
                    None,
                );
                // libusb may still invoke the callback. Keep the transfer,
                // handle and rig lock alive until process exit.
                std::mem::forget((self.pending, self.handle, self.lease));
                return Err("The Variax USB interrupt did not quiesce. Its USB claim and rig lock are retained until Workbench exits.".into());
            }
        }
        Ok(())
    }
}
