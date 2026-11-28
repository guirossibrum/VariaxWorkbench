use super::topology::Topology;
use crate::identity::REQUEST;
use crate::transport::winmm::completion::{Callback, Completions, INPUT_BUFFERS};
use crate::transport::winmm::{Backend, Direction, Input, Inventory, ReceiveWindow, ReleaseStep};
use std::cell::UnsafeCell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Media::Audio::{
    CALLBACK_FUNCTION, MHDR_DONE, MHDR_INQUEUE, MIDIHDR, midiInAddBuffer, midiInClose, midiInGetID,
    midiInOpen, midiInPrepareHeader, midiInReset, midiInStart, midiInStop, midiInUnprepareHeader,
    midiOutClose, midiOutGetID, midiOutLongMsg, midiOutOpen, midiOutPrepareHeader, midiOutReset,
    midiOutUnprepareHeader,
};
use windows_sys::Win32::Media::{
    MM_MIM_CLOSE, MM_MIM_ERROR, MM_MIM_LONGDATA, MM_MIM_LONGERROR, MM_MIM_MOREDATA, MM_MOM_CLOSE,
    MM_MOM_DONE,
};

const HEADER_SIZE: u32 = size_of::<MIDIHDR>() as u32;
const BUFFER_SIZE: usize = 256;
const POLL: Duration = Duration::from_millis(2);

/// Private while the driver-specific timing and binding assumptions are
/// unresolved. No app entry point constructs or runs the native candidate.
pub(super) struct LongBackend {
    topology: Topology,
    observed: Option<u64>,
    input: Option<Endpoint<INPUT_BUFFERS>>,
    output: Option<Endpoint<1>>,
    window: Option<ReceiveWindow>,
    next: usize,
}

impl LongBackend {
    pub(super) fn new() -> Result<Self, String> {
        Ok(Self {
            topology: Topology::register()?,
            observed: None,
            input: None,
            output: None,
            window: None,
            next: 0,
        })
    }

    fn check_epoch(&self) -> Result<(), String> {
        if Some(self.topology.epoch()?) != self.observed {
            return Err("WinMM topology changed since verification".into());
        }
        Ok(())
    }
}

impl Backend for LongBackend {
    fn snapshot(&mut self) -> Result<(u64, Inventory), String> {
        self.observed = None;
        let snapshot = self.topology.stable_snapshot()?;
        self.observed = Some(snapshot.0);
        Ok(snapshot)
    }

    fn open(&mut self, direction: Direction, id: u32, deadline: Instant) -> Result<(), String> {
        self.check_epoch()?;
        match direction {
            Direction::Input => open(&mut self.input, direction, id, deadline)?,
            Direction::Output => {
                open(&mut self.output, direction, id, deadline)?;
                let output = self.output.as_mut().unwrap();
                output.write_request(&REQUEST);
                // Keep this driver call ahead of the route's final
                // cancellation check before actual submission.
                output.prepare(0, deadline)?;
            }
        }
        self.check_epoch()
    }

    fn start_input(&mut self, window: &ReceiveWindow, deadline: Instant) -> Result<(), String> {
        self.check_epoch()?;
        let input = self.input.as_mut().ok_or("WinMM input is not open")?;
        if input.start_attempted || input.prepare_attempted.iter().any(|&attempted| attempted) {
            return Err("WinMM input window was already started".into());
        }
        self.window = Some(window.clone());
        self.next = 0;
        for slot in 0..INPUT_BUFFERS {
            input.prepare(slot, deadline)?;
            input.queue(slot, deadline)?;
        }
        before(deadline)?;
        input.start_attempted = true;
        // SAFETY: This endpoint owns an open input handle and submitted all
        // prepared buffers. Its callback context and buffers remain pinned.
        check("midiInStart", unsafe { midiInStart(input.handle) })
    }

    fn submit_identity(&mut self, request: &[u8; 6], deadline: Instant) -> Result<(), String> {
        if request != &REQUEST {
            return Err("WinMM candidate only submits the universal identity request".into());
        }
        let input = self.input.as_ref().ok_or("WinMM input is not open")?;
        let output = self.output.as_ref().ok_or("WinMM output is not open")?;
        if input.completions().gap() || !input.start_attempted {
            return Err("WinMM input lost its initial receive window".into());
        }
        if !output.prepare_attempted[0] {
            return Err("WinMM output request is not prepared".into());
        }
        self.check_epoch()?;
        output.completions().arm();
        output.queue(0, deadline)?;
        // A completion observed before successful submission poisons ingress.
        // This software boundary cannot prove when the driver received bytes.
        input.completions().arm();
        Ok(())
    }

    fn receive(
        &mut self,
        deadline: Instant,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Input, String> {
        let input = self.input.as_ref().ok_or("WinMM input is not open")?;
        let window = self
            .window
            .as_ref()
            .ok_or("WinMM input window is missing")?;
        let output = self.output.as_ref().ok_or("WinMM output is not open")?;
        loop {
            if cancelled() {
                return Ok(Input::Cancelled);
            }
            self.check_epoch()?;
            if Instant::now() >= deadline {
                return Ok(Input::Deadline);
            }
            let completions = input.completions();
            if completions.gap() || output.completions().gap() || self.next == INPUT_BUFFERS {
                return Ok(Input::Gap);
            }
            if output.completions().returned(0) && completions.returned(self.next) {
                // A reset-triggered MOM_DONE must never establish transmission.
                output.check_return_flags()?;
                let data = input.read_returned(self.next);
                self.next += 1;
                return Ok(match data {
                    Some(bytes) if !completions.gap() => Input::LongData(window.clone(), bytes),
                    _ => Input::Gap,
                });
            }
            pause(deadline);
        }
    }

    fn release(
        &mut self,
        direction: Direction,
        step: ReleaseStep,
        deadline: Instant,
    ) -> Result<(), String> {
        match direction {
            Direction::Input => release(&mut self.input, step, deadline),
            Direction::Output => release(&mut self.output, step, deadline),
        }
    }
}

struct Buffer {
    header: UnsafeCell<MIDIHDR>,
    bytes: UnsafeCell<[u8; BUFFER_SIZE]>,
}

struct Endpoint<const N: usize> {
    direction: Direction,
    handle: *mut core::ffi::c_void,
    resources: Option<Box<Resources<N>>>,
    prepare_attempted: [bool; N],
    start_attempted: bool,
}

struct Resources<const N: usize> {
    buffers: Box<[Buffer; N]>,
    completions: Completions<N>,
}

impl<const N: usize> Endpoint<N> {
    fn new(direction: Direction) -> Self {
        let buffers = Box::new(std::array::from_fn(|_| Buffer {
            header: UnsafeCell::new(MIDIHDR::default()),
            bytes: UnsafeCell::new([0; BUFFER_SIZE]),
        }));
        for buffer in buffers.iter() {
            // SAFETY: Neither allocation is shared yet. The data array
            // remains in this same heap allocation throughout driver use.
            unsafe {
                *buffer.header.get() = MIDIHDR {
                    lpData: buffer.bytes.get().cast(),
                    dwBufferLength: BUFFER_SIZE as u32,
                    ..Default::default()
                };
            }
        }
        let completions =
            Completions::new(std::array::from_fn(|i| buffers[i].header.get() as usize));
        Self {
            direction,
            handle: null_mut(),
            resources: Some(Box::new(Resources {
                buffers,
                completions,
            })),
            prepare_attempted: [false; N],
            start_attempted: false,
        }
    }

    fn resources(&self) -> &Resources<N> {
        self.resources.as_deref().unwrap()
    }

    fn completions(&self) -> &Completions<N> {
        &self.resources().completions
    }

    fn write_request(&mut self, request: &[u8; 6]) {
        let buffer = &self.resources().buffers[0];
        // SAFETY: The caller just opened the output direction and has yet
        // to prepare or submit its fresh header.
        unsafe {
            (&mut *buffer.bytes.get())[..request.len()].copy_from_slice(request);
            (*buffer.header.get()).dwBufferLength = request.len() as u32;
        }
    }

    fn prepare(&mut self, slot: usize, deadline: Instant) -> Result<(), String> {
        before(deadline)?;
        self.prepare_attempted[slot] = true;
        let header = self.resources().buffers[slot].header.get();
        // SAFETY: Each header is in a stable allocation and has a stable
        // backing array. Only the endpoint driver accesses it during prepare.
        unsafe {
            match self.direction {
                Direction::Input => check(
                    "midiInPrepareHeader",
                    midiInPrepareHeader(self.handle, header, HEADER_SIZE),
                ),
                Direction::Output => check(
                    "midiOutPrepareHeader",
                    midiOutPrepareHeader(self.handle, header, HEADER_SIZE),
                ),
            }
        }
    }

    fn queue(&self, slot: usize, deadline: Instant) -> Result<(), String> {
        before(deadline)?;
        self.completions().queue(slot)?;
        let header = self.resources().buffers[slot].header.get();
        // SAFETY: The endpoint prepared this header and holds both it and its
        // data until WinMM returns ownership and unprepare succeeds.
        unsafe {
            match self.direction {
                Direction::Input => check(
                    "midiInAddBuffer",
                    midiInAddBuffer(self.handle, header, HEADER_SIZE),
                ),
                Direction::Output => check(
                    "midiOutLongMsg",
                    midiOutLongMsg(self.handle, header, HEADER_SIZE),
                ),
            }
        }
    }

    fn read_returned(&self, slot: usize) -> Option<Vec<u8>> {
        if !self.completions().returned(slot) {
            return None;
        }
        let buffer = &self.resources().buffers[slot];
        // SAFETY: The callback handed this header back and published its state.
        // The endpoint never requeues a header during this exchange.
        unsafe {
            let header = &*buffer.header.get();
            let length = header.dwBytesRecorded as usize;
            if header.dwFlags & (MHDR_DONE | MHDR_INQUEUE) != MHDR_DONE
                || header.dwBufferLength != BUFFER_SIZE as u32
                || header.lpData != buffer.bytes.get().cast()
                || length == 0
                || length > BUFFER_SIZE
            {
                return None;
            }
            Some((&*buffer.bytes.get())[..length].to_vec())
        }
    }

    fn check_return_flags(&self) -> Result<(), String> {
        for (slot, buffer) in self.resources().buffers.iter().enumerate() {
            if self.completions().returned(slot) {
                // SAFETY: An acquired return indicates that the driver no
                // longer writes the header. No buffer is ever resubmitted.
                let flags = unsafe { (*buffer.header.get()).dwFlags };
                if flags & (MHDR_DONE | MHDR_INQUEUE) != MHDR_DONE {
                    return Err(format!(
                        "WinMM returned header {slot} with flags {flags:#x}"
                    ));
                }
            }
        }
        Ok(())
    }

    fn unprepare(&mut self, deadline: Instant) -> Result<(), String> {
        if !self.completions().drained() {
            return Err("WinMM still owns a buffer".into());
        }
        for slot in 0..N {
            if !self.prepare_attempted[slot] {
                continue;
            }
            before(deadline)?;
            let header = self.resources().buffers[slot].header.get();
            // SAFETY: No submitted header is still owned by the driver.
            // The allocations are kept alive until successful checked close.
            unsafe {
                match self.direction {
                    Direction::Input => check(
                        "midiInUnprepareHeader",
                        midiInUnprepareHeader(self.handle, header, HEADER_SIZE),
                    )?,
                    Direction::Output => check(
                        "midiOutUnprepareHeader",
                        midiOutUnprepareHeader(self.handle, header, HEADER_SIZE),
                    )?,
                }
            }
            self.prepare_attempted[slot] = false;
        }
        Ok(())
    }
}

impl<const N: usize> Drop for Endpoint<N> {
    fn drop(&mut self) {
        if !self.handle.is_null()
            && let Some(resources) = self.resources.take()
        {
            // After uncertain release, WinMM may still own the allocations or
            // invoke callbacks. Retain them until process exit.
            let _ = Box::into_raw(resources);
        }
    }
}

fn open<const N: usize>(
    destination: &mut Option<Endpoint<N>>,
    direction: Direction,
    id: u32,
    deadline: Instant,
) -> Result<(), String> {
    before(deadline)?;
    if destination.is_some() || id == u32::MAX {
        return Err("Invalid WinMM open state or mapper ID".into());
    }
    let endpoint = destination.insert(Endpoint::new(direction));
    let context = std::ptr::from_ref(endpoint.completions()) as usize;
    let mut actual_id = u32::MAX;
    // SAFETY: Supplies a direction-specific callback with matching context
    // type, and writable outputs. A partially acquired handle stays owned.
    unsafe {
        let opened = match direction {
            Direction::Input => check(
                "midiInOpen",
                midiInOpen(
                    &mut endpoint.handle,
                    id,
                    input_callback as *const () as usize,
                    context,
                    CALLBACK_FUNCTION,
                ),
            ),
            Direction::Output => check(
                "midiOutOpen",
                midiOutOpen(
                    &mut endpoint.handle,
                    id,
                    output_callback as *const () as usize,
                    context,
                    CALLBACK_FUNCTION,
                ),
            ),
        };
        endpoint.completions().bind(endpoint.handle as usize);
        opened?;
        if endpoint.handle.is_null() {
            // A success result without a handle cannot certify the callback
            // lifetime. Retain the context even though there is no close call.
            let _ = Box::into_raw(endpoint.resources.take().unwrap());
            return Err("WinMM reported success without an open handle".into());
        }
        before(deadline)?;
        match direction {
            Direction::Input => check("midiInGetID", midiInGetID(endpoint.handle, &mut actual_id))?,
            Direction::Output => check(
                "midiOutGetID",
                midiOutGetID(endpoint.handle, &mut actual_id),
            )?,
        }
    }
    if id != actual_id {
        return Err(format!(
            "WinMM {direction:?} bound ID {actual_id}, expected {id}"
        ));
    }
    Ok(())
}

fn release<const N: usize>(
    owned: &mut Option<Endpoint<N>>,
    step: ReleaseStep,
    deadline: Instant,
) -> Result<(), String> {
    let Some(endpoint) = owned.as_mut() else {
        return Ok(());
    };
    if endpoint.handle.is_null() {
        if endpoint.resources.is_none() {
            return Err("WinMM callback release cannot be verified without a handle".into());
        }
        // An ordinary failed open with no acquired handle owns no teardown.
        *owned = None;
        return Ok(());
    }
    before(deadline)?;
    match step {
        ReleaseStep::StopInput => {
            if endpoint.direction != Direction::Input {
                return Err("Invalid WinMM output stop".into());
            }
            if endpoint.start_attempted {
                // SAFETY: The endpoint owns this input handle. Buffers stay
                // allocated while stop returns any outstanding data.
                check("midiInStop", unsafe { midiInStop(endpoint.handle) })?;
            }
        }
        ReleaseStep::Reset => {
            // SAFETY: The endpoint owns this direction's handle and retains
            // its callback context and all prepared buffers across reset.
            unsafe {
                match endpoint.direction {
                    Direction::Input => check("midiInReset", midiInReset(endpoint.handle))?,
                    Direction::Output => check("midiOutReset", midiOutReset(endpoint.handle))?,
                }
            }
        }
        ReleaseStep::ReturnBuffers => {
            wait(deadline, || endpoint.completions().drained())?;
            endpoint.check_return_flags()?;
        }
        ReleaseStep::Unprepare => endpoint.unprepare(deadline)?,
        ReleaseStep::Close => {
            if endpoint
                .prepare_attempted
                .iter()
                .any(|attempted| *attempted)
                || !endpoint.completions().drained()
            {
                return Err("WinMM close requires drained, unprepared buffers".into());
            }
            // SAFETY: The endpoint retains callback storage until success
            // plus the close callback, and no header is pending or prepared.
            unsafe {
                match endpoint.direction {
                    Direction::Input => check("midiInClose", midiInClose(endpoint.handle))?,
                    Direction::Output => check("midiOutClose", midiOutClose(endpoint.handle))?,
                }
            }
            wait(deadline, || endpoint.completions().close_seen())?;
            endpoint.handle = null_mut();
            *owned = None;
        }
    }
    before(deadline)
}

unsafe extern "system" fn input_callback(
    handle: *mut core::ffi::c_void,
    message: u32,
    context: usize,
    param: usize,
    _: usize,
) {
    let event = match message {
        MM_MIM_CLOSE => Callback::Close,
        MM_MIM_LONGDATA | MM_MIM_LONGERROR => Callback::Return {
            header: param,
            invalid: message == MM_MIM_LONGERROR,
        },
        MM_MIM_ERROR | MM_MIM_MOREDATA => Callback::Gap,
        _ => return,
    };
    // SAFETY: This exact pointer was passed to midiInOpen. It remains live
    // until successful close plus callback drain, or is retained on failure.
    unsafe { &*(context as *const Completions<INPUT_BUFFERS>) }.callback(handle as usize, event);
}

unsafe extern "system" fn output_callback(
    handle: *mut core::ffi::c_void,
    message: u32,
    context: usize,
    param: usize,
    _: usize,
) {
    let event = match message {
        MM_MOM_CLOSE => Callback::Close,
        MM_MOM_DONE => Callback::Return {
            header: param,
            invalid: false,
        },
        _ => return,
    };
    // SAFETY: The output open passes a one-header callback context with the
    // same ownership rules as the input context.
    unsafe { &*(context as *const Completions<1>) }.callback(handle as usize, event);
}

fn check(operation: &str, code: u32) -> Result<(), String> {
    if code != 0 {
        return Err(format!("{operation}: MMRESULT {code}"));
    }
    Ok(())
}

fn before(deadline: Instant) -> Result<(), String> {
    if Instant::now() >= deadline {
        return Err("WinMM deadline expired".into());
    }
    Ok(())
}

fn pause(deadline: Instant) {
    std::thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
}

fn wait(deadline: Instant, ready: impl Fn() -> bool) -> Result<(), String> {
    loop {
        before(deadline)?;
        if ready() {
            return Ok(());
        }
        pause(deadline);
    }
}
