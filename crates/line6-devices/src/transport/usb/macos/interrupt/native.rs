use super::super::{Attachment, PODXT_MIDI, open_ready_with_lease};
use super::transfer::Transfer;
use super::{
    Completion, Gap, Ingress, InterruptBackend, QUARANTINED, ROUTE, Receiver, interrupt_fact,
};
use crate::device_lock::{DeviceLock, FollowDeviceLock};
use crate::session::{Boundary, Link, Outcome, Path, Receive};
use crate::transport::usb::UsbInterfaceLink;
use rusb::{UsbContext, ffi};
use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Driverless interrupt ingress for interface 0 of the selected generation.
/// Callers must process a received prefix before invalidating stream coverage
/// and must account for pending ingress before releasing the interface.
pub struct PodxtInterruptLink {
    receiver: Receiver<NativeBackend>,
}

enum InterruptLease {
    Follow(Arc<FollowDeviceLock<'static>>),
    Foreground(Arc<DeviceLock>),
}

impl InterruptLease {
    fn cleanup_failed(&self) {
        match self {
            Self::Follow(lease) => lease.cleanup_failed(),
            Self::Foreground(lease) => {
                let _ = lease;
            }
        }
    }
}

impl PodxtInterruptLink {
    pub fn open_ready(
        rig: Arc<FollowDeviceLock<'static>>,
        registry_id: u64,
        expected: &Attachment,
        before_open: impl FnOnce() -> Result<(), String>,
    ) -> Result<Self, String> {
        Self::open_with_lease(
            InterruptLease::Follow(rig),
            registry_id,
            expected,
            before_open,
        )
    }

    /// Hold the foreground CLI lease even if an outstanding transfer is quarantined.
    pub fn open_foreground(
        rig: Arc<DeviceLock>,
        registry_id: u64,
        expected: &Attachment,
        before_open: impl FnOnce() -> Result<(), String>,
    ) -> Result<Self, String> {
        Self::open_with_lease(
            InterruptLease::Foreground(rig),
            registry_id,
            expected,
            before_open,
        )
    }

    fn open_with_lease(
        rig: InterruptLease,
        registry_id: u64,
        expected: &Attachment,
        before_open: impl FnOnce() -> Result<(), String>,
    ) -> Result<Self, String> {
        let link =
            open_ready_with_lease(rig, PODXT_MIDI, registry_id, expected, ROUTE, before_open)?;
        Ok(Self {
            receiver: Receiver::new(NativeBackend {
                pending: None,
                link: Some(link),
            }),
        })
    }

    /// Arm interface 0 before admitting companion or editor work.
    pub fn arm(&mut self) -> Result<(), String> {
        match self.receiver.arm() {
            Ok(true) => Ok(()),
            Ok(false) => Err("PODxt USB interrupt coverage has ended.".into()),
            Err(reason) => Err(reason.to_string()),
        }
    }

    /// Wait up to the scheduler budget. A deadline leaves the transfer active.
    pub fn poll(&mut self, wait: Duration) -> Ingress {
        match self.receiver.poll(wait) {
            Ingress::Packet(prefix) => match self.receiver.arm() {
                Ok(_) => Ingress::Packet(prefix),
                Err(reason) => Ingress::Gap { prefix, reason },
            },
            other => other,
        }
    }

    /// Stop submitting, request cancellation once, and continue polling
    /// until the terminal callback has been accounted for.
    pub fn request_stop(&mut self) -> Result<(), Gap> {
        self.receiver.request_stop()
    }

    /// Check interface release after the final completion has been consumed.
    pub fn finish(&mut self) -> Result<(), String> {
        self.receiver.finish()
    }

    /// Stop the interrupt receiver and check or quarantine the USB release.
    pub fn finish_checked(self) -> Result<(), String> {
        self.receiver.finish_checked()
    }

    /// Finalize after the caller's drain budget. A still-owned transfer and
    /// its claim and lease are quarantined until process exit. Call this on
    /// the worker to report the result to the UI.
    pub fn finish_or_quarantine(self) -> Result<(), String> {
        self.receiver.finish_or_quarantine()
    }
}

impl Link for PodxtInterruptLink {
    fn route_class(&self) -> crate::session::RouteClass {
        ROUTE
    }

    fn path(&self) -> Path {
        PODXT_MIDI.path
    }

    fn usb_packet_size(&self) -> Option<usize> {
        Some(PODXT_MIDI.packet)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.arm()?;
        self.receiver.backend.link().write_usb_packets(bytes)
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        match self.receive(wait)? {
            Receive::Deadline => Ok(None),
            Receive::Packet(bytes) => Ok(Some(bytes)),
            Receive::Gap { reason, .. } => Err(reason),
        }
    }

    fn receive(&mut self, wait: Duration) -> Result<Receive, String> {
        match self.poll(wait) {
            Ingress::Deadline => Ok(Receive::Deadline),
            Ingress::Packet(bytes) => Ok(Receive::Packet(bytes)),
            Ingress::Gap { prefix, reason } => Ok(Receive::Gap {
                prefix,
                reason: reason.to_string(),
            }),
            Ingress::Stopped => Err("PODxt USB interrupt coverage has ended.".into()),
        }
    }

    fn check_receive_continuity(&mut self) -> Result<(), String> {
        if self.receiver.has_gap() {
            return Err("PODxt USB interrupt coverage has ended.".into());
        }
        Ok(())
    }

    fn elapsed(&self) -> Duration {
        self.receiver
            .backend
            .link
            .as_ref()
            .expect("PODxt USB link retained")
            .elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

struct NativeBackend {
    pending: Option<Transfer>,
    link: Option<UsbInterfaceLink<InterruptLease>>,
}

impl NativeBackend {
    fn link(&mut self) -> &mut UsbInterfaceLink<InterruptLease> {
        self.link.as_mut().expect("PODxt USB link retained")
    }
}

impl InterruptBackend for NativeBackend {
    fn submit(&mut self, ticket: u64, endpoint: u8, capacity: usize) -> Result<(), String> {
        assert!(self.pending.is_none());
        let mut transfer = Transfer::new(ticket, capacity)?;
        transfer.submit(&self.link().handle, endpoint)?;
        self.pending = Some(transfer);
        Ok(())
    }

    fn wait(&mut self, wait: Duration) -> Result<Option<Completion>, String> {
        let started = Instant::now();
        let mut pumped = false;
        loop {
            let transfer = self.pending.as_ref().expect("pending USB transfer");
            if let Some((status, actual)) = transfer.take_terminal() {
                let transfer = self.pending.take().expect("completed USB transfer");
                return Ok(Some(transfer.into_completion(status, actual)));
            }
            let remaining = wait.saturating_sub(started.elapsed());
            if pumped && remaining.is_zero() {
                return Ok(None);
            }
            // libusb serializes event handling with synchronous I/O on the
            // other interface sharing this context.
            match self
                .link()
                .handle
                .context()
                .handle_events(Some(remaining.min(MAX_EVENT_WAIT)))
            {
                Ok(()) | Err(rusb::Error::Interrupted) => {}
                Err(error) => return Err(format!("Wait for PODxt USB interrupt IN: {error}")),
            }
            pumped = true;
        }
    }

    fn cancel(&mut self) -> Result<(), String> {
        let transfer = self.pending.as_ref().expect("cancelling USB transfer");
        let result = transfer.cancel();
        match result {
            ffi::constants::LIBUSB_SUCCESS | ffi::constants::LIBUSB_ERROR_NOT_FOUND => Ok(()),
            error => Err(format!(
                "Cancel PODxt USB interrupt IN: libusb error {error}"
            )),
        }
    }

    fn checked_release(&mut self) -> Result<(), String> {
        assert!(self.pending.is_none());
        self.link().finish_checked()
    }

    fn quarantine_pending(&mut self) {
        let transfer = self.pending.take().expect("PODxt USB transfer retained");
        let link = self.link.take().expect("PODxt USB link retained");
        link._rig.cleanup_failed();
        // The callback may still run on another libusb event handler. Keep
        // the allocations and OS rig lock alive without blocking shutdown.
        std::mem::forget((transfer, link));
    }
}

impl Drop for NativeBackend {
    fn drop(&mut self) {
        if self.pending.is_some() {
            self.quarantine_pending();
            interrupt_fact(Boundary::InterruptQuarantine, Outcome::Quarantined);
            let _ = writeln!(std::io::stderr(), "{QUARANTINED}");
        }
    }
}

// Another interface can handle the callback on the shared libusb context.
// Recheck its completion frequently even when that event waiter is active.
const MAX_EVENT_WAIT: Duration = Duration::from_millis(2);
