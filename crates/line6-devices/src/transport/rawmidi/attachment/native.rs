use std::io;
use std::os::fd::{IntoRawFd, OwnedFd};

#[allow(unsafe_code)]
pub(super) fn close_once(port: OwnedFd) -> io::Result<()> {
    let fd = port.into_raw_fd();
    // SAFETY: the owned descriptor was consumed. Linux releases its number
    // even on EINTR, so retrying could close an unrelated descriptor.
    if unsafe { libc::close(fd) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// ALSA's STATUS ioctl reports and clears bytes dropped by the input queue.
#[cfg(target_pointer_width = "64")]
#[allow(unsafe_code)]
pub(super) fn check_input_overruns(port: &std::fs::File) -> Result<(), String> {
    use std::os::fd::AsRawFd;

    // Linux UAPI sound/asound.h, struct snd_rawmidi_status (64-bit).
    #[repr(C)]
    struct Status {
        stream: libc::c_int,
        timestamp: libc::timespec,
        available: usize,
        overruns: usize,
        reserved: [u8; 16],
    }

    const STATUS: libc::Ioctl = libc::_IOWR::<Status>(b'W' as u32, 0x20);
    let mut status = Status {
        stream: 1, // SNDRV_RAWMIDI_STREAM_INPUT
        timestamp: libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        },
        available: 0,
        overruns: 0,
        reserved: [0; 16],
    };
    // SAFETY: the file owns the descriptor and status has the Linux UAPI
    // layout and storage for the full read/write argument.
    if unsafe { libc::ioctl(port.as_raw_fd(), STATUS, &raw mut status) } < 0 {
        return Err(format!(
            "Cannot check ALSA MIDI input loss: {}",
            io::Error::last_os_error()
        ));
    }
    if status.overruns > 0 {
        return Err(format!("ALSA MIDI input lost {} bytes.", status.overruns));
    }
    Ok(())
}

#[cfg(not(target_pointer_width = "64"))]
pub(super) fn check_input_overruns(_: &std::fs::File) -> Result<(), String> {
    Err("ALSA MIDI input loss checks are unavailable on this target.".into())
}
