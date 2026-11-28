use super::{Completion, Status};
#[cfg(target_os = "macos")]
use rusb::GlobalContext;
use rusb::ffi;
use std::ffi::c_int;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

type Terminal = Mutex<Option<(Status, Option<usize>)>>;

pub(super) struct Transfer {
    raw: NonNull<ffi::libusb_transfer>,
    terminal: Arc<Terminal>,
    buffer: Vec<u8>,
    ticket: u64,
}

impl Transfer {
    pub(super) fn new(ticket: u64, capacity: usize) -> Result<Self, String> {
        let buffer = vec![0; capacity];
        let terminal = Arc::new(Mutex::new(None));
        // SAFETY: Allocate a libusb interrupt transfer with zero iso packets.
        let raw = NonNull::new(unsafe { ffi::libusb_alloc_transfer(0) })
            .ok_or("Cannot allocate PODxt USB interrupt IN transfer.")?;
        Ok(Self {
            raw,
            terminal,
            buffer,
            ticket,
        })
    }

    #[cfg(target_os = "macos")]
    pub(super) fn submit(
        &mut self,
        handle: &rusb::DeviceHandle<GlobalContext>,
        endpoint: u8,
    ) -> Result<(), String> {
        self.prepare(handle.as_raw(), endpoint);
        // SAFETY: The initialized transfer, handle and heap allocations stay
        // alive through the callback. Only libusb accesses the in-flight
        // buffer. A failed submit never schedules a callback.
        let result = unsafe { ffi::libusb_submit_transfer(self.raw.as_ptr()) };
        if result == ffi::constants::LIBUSB_SUCCESS {
            Ok(())
        } else {
            Err(format!(
                "Submit PODxt USB interrupt IN: libusb error {result}"
            ))
        }
    }

    fn prepare(&mut self, handle: *mut ffi::libusb_device_handle, endpoint: u8) {
        // SAFETY: This initializes an allocated transfer before submission.
        unsafe {
            ffi::libusb_fill_interrupt_transfer(
                self.raw.as_ptr(),
                handle,
                endpoint,
                self.buffer.as_mut_ptr(),
                self.buffer.len() as c_int,
                complete,
                Arc::as_ptr(&self.terminal).cast_mut().cast(),
                0, // No transfer timeout. Event waits are bounded separately.
            );
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn cancel(&self) -> c_int {
        // SAFETY: libusb permits cancellation racing with its callback.
        // The owner retains the allocated transfer until after publication.
        unsafe { ffi::libusb_cancel_transfer(self.raw.as_ptr()) }
    }

    pub(super) fn take_terminal(&self) -> Option<(Status, Option<usize>)> {
        self.terminal
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    pub(super) fn into_completion(mut self, status: Status, actual: Option<usize>) -> Completion {
        Completion {
            ticket: self.ticket,
            status,
            actual,
            buffer: std::mem::take(&mut self.buffer),
        }
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        // SAFETY: NativeBackend drops a transfer only after failed submission
        // or terminal publication. libusb permits freeing it in the callback
        // itself and has no automatic-free flags set.
        unsafe { ffi::libusb_free_transfer(self.raw.as_ptr()) };
    }
}

extern "system" fn complete(raw: *mut ffi::libusb_transfer) {
    // SAFETY: Libusb calls this once, at terminal completion, with the same
    // transfer. The owner keeps both allocations alive until publication.
    let (terminal, result) = unsafe {
        let transfer = &*raw;
        (
            &*transfer.user_data.cast::<Terminal>(),
            decode_terminal(transfer.status, transfer.actual_length),
        )
    };
    // Publication is the callback's final access to transfer-owned memory.
    *terminal.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(result);
}

fn decode_terminal(status: c_int, actual: c_int) -> (Status, Option<usize>) {
    use ffi::constants::*;
    match status {
        LIBUSB_TRANSFER_COMPLETED => (Status::Completed, usize::try_from(actual).ok()),
        LIBUSB_TRANSFER_TIMED_OUT => (Status::TimedOut, usize::try_from(actual).ok()),
        LIBUSB_TRANSFER_CANCELLED => (Status::Cancelled, usize::try_from(actual).ok()),
        LIBUSB_TRANSFER_NO_DEVICE => (Status::Detached, None),
        _ => (Status::Failed, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffi::constants::*;

    #[test]
    fn callback_publishes_status_and_count_once_without_submitting_to_usb() {
        let mut transfer = Transfer::new(7, 16).unwrap();
        transfer.prepare(std::ptr::null_mut(), 0x84);
        assert!(transfer.take_terminal().is_none());
        // SAFETY: This transfer is allocated and initialized, and no native
        // submission exists. Simulate libusb's terminal callback here.
        unsafe {
            let raw = transfer.raw.as_ptr();
            assert_eq!((*raw).timeout, 0);
            (*raw).buffer.write(0xf2);
            (*raw).buffer.add(1).write(0xee);
            (*raw).actual_length = 1;
            (*raw).status = LIBUSB_TRANSFER_TIMED_OUT;
            ((*raw).callback)(raw);
        }
        let (status, actual) = transfer.take_terminal().unwrap();
        assert_eq!((status, actual), (Status::TimedOut, Some(1)));
        assert!(transfer.take_terminal().is_none());
        let terminal = transfer.into_completion(status, actual);
        assert_eq!(terminal.ticket, 7);
        assert_eq!(terminal.buffer[..2], [0xf2, 0xee]);
    }

    #[test]
    fn callback_count_is_untrusted_on_transport_failure_or_invalid_length() {
        assert_eq!(
            decode_terminal(LIBUSB_TRANSFER_NO_DEVICE, 6),
            (Status::Detached, None)
        );
        assert_eq!(
            decode_terminal(LIBUSB_TRANSFER_OVERFLOW, 16),
            (Status::Failed, None)
        );
        assert_eq!(
            decode_terminal(LIBUSB_TRANSFER_COMPLETED, -1),
            (Status::Completed, None)
        );
        assert_eq!(
            decode_terminal(LIBUSB_TRANSFER_CANCELLED, 6),
            (Status::Cancelled, Some(6))
        );
    }
}
