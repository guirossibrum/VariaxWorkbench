//! Source-qualified POD X3 / X3 Live connection descriptions.
//!
//! These records do not admit a USB route, execute startup, or open audio.
//! Linux source: torvalds/linux 13781efe819fdb9a5f5b786f7711214566dde6f0,
//! `sound/usb/line6/podhd.c:99-142,175-237,441-442,487-509`,
//! `sound/usb/line6/driver.c:340-402,468-471,783-788`, `pcm.c:246-268`.
//! Historical descriptor reports: line6linux `driver/branches/x3/x3_info/`
//! `lsusb_x3:29-97` and `lsusb_x3live:28-96`
//! (see docs/reference/x3-wire-transactions.md).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferType {
    Isochronous,
    Bulk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub address: u8,
    pub max_packet: u16,
    pub transfer: TransferType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioShape {
    pub rate_hz: u32,
    pub bits_per_sample: u8,
    pub sample_format: &'static str,
    pub playback_channels: u8,
    pub capture_channels: u8,
    pub capture_pairs: [&'static str; 4],
    pub capture_needs_playback_helper: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionDescription {
    pub name: &'static str,
    pub vendor_id: u16,
    pub product_id: u16,
    pub audio_interface: u8,
    pub audio_alternate: u8,
    pub audio_in: Endpoint,
    pub audio_out: Endpoint,
    pub control_interface: u8,
    pub control_alternate: u8,
    pub control_in: Endpoint,
    pub control_out: Endpoint,
    pub audio: AudioShape,
}

const COMMON: ConnectionDescription = ConnectionDescription {
    name: "POD X3",
    vendor_id: 0x0e41,
    product_id: 0x414a,
    audio_interface: 0,
    audio_alternate: 1,
    audio_in: Endpoint {
        address: 0x86,
        max_packet: 170,
        transfer: TransferType::Isochronous,
    },
    audio_out: Endpoint {
        address: 0x02,
        max_packet: 46,
        transfer: TransferType::Isochronous,
    },
    control_interface: 1,
    control_alternate: 0,
    control_in: Endpoint {
        address: 0x81,
        max_packet: 64,
        transfer: TransferType::Bulk,
    },
    control_out: Endpoint {
        address: 0x01,
        max_packet: 64,
        transfer: TransferType::Bulk,
    },
    audio: AudioShape {
        rate_hz: 48_000,
        bits_per_sample: 24,
        sample_format: "S24_3LE",
        playback_channels: 2,
        capture_channels: 8,
        capture_pairs: ["main", "tone 1", "tone 2", "raw"],
        capture_needs_playback_helper: true,
    },
};

pub const CONNECTIONS: [ConnectionDescription; 2] = [
    COMMON,
    ConnectionDescription {
        name: "POD X3 Live",
        product_id: 0x414b,
        ..COMMON
    },
];

/// Returns only source-described models; X3 Pro and other vendors are absent.
pub fn description(vendor: u16, product: u16) -> Option<&'static ConnectionDescription> {
    CONNECTIONS
        .iter()
        .find(|row| row.vendor_id == vendor && row.product_id == product)
}

/// Pure fake of one Linux driver startup. No trait can be backed by a device.
/// It is available only to tests and test-support builds.
#[cfg(any(test, feature = "test-support"))]
pub mod fake_startup {
    use std::collections::VecDeque;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Event {
        DelayMs(u16),
        VendorOut {
            request: u8,
            value: u16,
            index: u16,
        },
        VendorIn {
            request: u8,
            value: u16,
            index: u16,
            length: u8,
        },
        SetFeature {
            value: u16,
            index: u16,
        },
        RegisterCard,
    }

    #[derive(Default)]
    pub struct Fake {
        pub events: Vec<Event>,
        /// One-based transfer index at which the fake returns an error.
        pub fail_at: Option<usize>,
        /// Values returned by successive length polls; defaults to the requested length.
        pub status: VecDeque<u8>,
        pub(super) transfers: usize,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub struct Report {
        pub startup: Result<(), &'static str>,
        pub serial: Result<(), &'static str>,
    }

    /// Synthetic stream intent only: capture needs the kernel playback helper.
    /// This does not start or negotiate an audio stream.
    #[derive(Debug, PartialEq, Eq)]
    pub struct StreamIntent {
        pub playback_pcm: bool,
        pub capture_pcm: bool,
        pub playback_helper: bool,
    }

    pub fn stream_intent(playback: bool, capture: bool) -> StreamIntent {
        StreamIntent {
            playback_pcm: playback,
            capture_pcm: capture,
            playback_helper: capture,
        }
    }

    impl Fake {
        fn transfer(&mut self, event: Event) -> Result<(), &'static str> {
            self.transfers += 1;
            self.events.push(event);
            if self.fail_at == Some(self.transfers) {
                Err("synthetic transfer failure")
            } else {
                Ok(())
            }
        }

        fn out(&mut self, value: u16, index: u16) -> Result<(), &'static str> {
            self.transfer(Event::VendorOut {
                request: 0x67,
                value,
                index,
            })
        }

        fn input(&mut self, value: u16, length: u8) -> Result<(), &'static str> {
            self.transfer(Event::VendorIn {
                request: 0x67,
                value,
                index: 0,
                length,
            })
        }

        fn read_data(&mut self, address: u16, len: u8) -> Result<(), &'static str> {
            self.out((u16::from(len) << 8) | 0x21, address)?;
            for _ in 0..50 {
                self.events.push(Event::DelayMs(2));
                self.input(0x12, 1)?;
                match self.status.pop_front().unwrap_or(len) {
                    0xff => continue,
                    actual if actual == len => return self.input(0x13, len),
                    _ => return Err("synthetic length mismatch"),
                }
            }
            Err("synthetic length timeout")
        }
    }

    /// Simulates `podhd_startup`, including its independent serial attempt
    /// and card-registration call after an initial startup error.
    pub fn run(fake: &mut Fake) -> Report {
        fake.events.push(Event::DelayMs(500));
        let startup = (|| {
            fake.out(0x11, 0)?;
            fake.input(0x11, 3)?;
            for index in 0..17 {
                fake.read_data(0xf000 + index * 8, 8)?;
            }
            fake.transfer(Event::SetFeature { value: 1, index: 0 })
        })();
        let serial = fake.read_data(0x80d0, 4);
        fake.events.push(Event::RegisterCard);
        Report { startup, serial }
    }
}

#[cfg(test)]
mod tests;
