//! Prepared, file-backed and synthetic capture sources. No OS stream is opened.
//!
//! This sealed interface accepts only owned PCM or caller-supplied WAV bytes.
//! It is an offline boundary for exercising the common capture session; it is
//! not a native adapter, hardware admission, or live stream initializer.

use crate::recording::capture::{
    CaptureContract, CaptureError, CaptureSession, InterfaceIdentity, ValidatedPlan,
};
use crate::recording::{STREAM_CHUNK_BYTES_MAX, TAKE_BYTES_CEILING, WavPcm, parse_wav};
use crate::rig::audio::SampleFormat;

fn sample_bytes(format: SampleFormat) -> Result<usize, CaptureError> {
    match format {
        SampleFormat::S16Le => Ok(2),
        SampleFormat::S24ThreeByteLe => Ok(3),
        SampleFormat::S24In32Le => Ok(4),
        SampleFormat::Float32 => Err(CaptureError::InvalidFormat),
    }
}

mod sealed {
    pub trait Sealed {}
}

/// The only implementations are the owned software sources in this module.
/// A future platform adapter requires a separate reviewed admission boundary.
pub trait HostAudioBackend: sealed::Sealed {
    fn identity(&self) -> InterfaceIdentity;
    fn clock(&self) -> (u32, u32);
    fn format(&self) -> SampleFormat;
    fn channels(&self) -> u8;
    /// Returns no more than `max_bytes` of aligned source-order PCM.
    fn read(&mut self, max_bytes: usize) -> Result<Option<Vec<u8>>, i32>;
}

/// A static source plan; constructing it never opens or starts a stream.
#[derive(Clone, Debug)]
pub struct PlannedStream {
    plan: ValidatedPlan,
    chunk_bytes: usize,
}

impl PlannedStream {
    pub fn new(plan: ValidatedPlan, frames_per_chunk: usize) -> Result<Self, CaptureError> {
        plan.revalidate()?;
        let contract = plan.contract();
        if !matches!(
            contract.identity,
            InterfaceIdentity::SoftwareFile | InterfaceIdentity::SoftwareSynthetic
        ) {
            return Err(CaptureError::ForgedOrChangedRoute);
        }
        let sample_bytes = sample_bytes(contract.format)?;
        let chunk_bytes = frames_per_chunk
            .checked_mul(usize::from(contract.channels))
            .and_then(|samples| samples.checked_mul(sample_bytes))
            .filter(|bytes| *bytes > 0 && *bytes <= STREAM_CHUNK_BYTES_MAX)
            .ok_or(CaptureError::MisalignedChunk)?;
        Ok(Self { plan, chunk_bytes })
    }

    pub fn contract(&self) -> CaptureContract {
        self.plan.contract()
    }

    /// Match the selected software identity and exact tuple before preparing.
    pub fn prepare<B: HostAudioBackend>(
        self,
        backend: B,
    ) -> Result<PreparedStream<B>, CaptureError> {
        self.plan.revalidate()?;
        let contract = self.plan.contract();
        if backend.identity() != contract.identity {
            return Err(CaptureError::ForgedOrChangedRoute);
        }
        if backend.clock() != contract.clock {
            return Err(CaptureError::InvalidClock);
        }
        if backend.format() != contract.format {
            return Err(CaptureError::InvalidFormat);
        }
        if backend.channels() != contract.channels {
            return Err(CaptureError::InvalidChannels);
        }
        Ok(PreparedStream {
            plan: self,
            backend,
        })
    }
}

/// A source and checked plan that have not yet created a recording session.
pub struct PreparedStream<B> {
    plan: PlannedStream,
    backend: B,
}

impl<B: HostAudioBackend> PreparedStream<B> {
    pub fn start(self, generation: u64) -> Result<SoftwareStream<B>, CaptureError> {
        let session = CaptureSession::start(self.plan.plan, generation)?;
        Ok(SoftwareStream {
            backend: self.backend,
            chunk_bytes: self.plan.chunk_bytes,
            session,
            owner: std::thread::current().id(),
            ended: false,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Frames(usize),
    Stopped,
}

/// Single-owner offline source and its common capture queue/take.
pub struct SoftwareStream<B> {
    backend: B,
    chunk_bytes: usize,
    session: CaptureSession,
    owner: std::thread::ThreadId,
    ended: bool,
}

impl<B: HostAudioBackend> SoftwareStream<B> {
    pub fn session(&self) -> &CaptureSession {
        &self.session
    }

    /// Pull one bounded source chunk, pass it through the real queue and
    /// drain it into the take. EOF stops and finalizes the take exactly once.
    pub fn feed(&mut self) -> Result<Feed, CaptureError> {
        if self.owner != std::thread::current().id() {
            return Err(CaptureError::WrongThread);
        }
        if self.ended {
            return self.session.retained_error().map_or(Ok(Feed::Stopped), Err);
        }
        let chunk = match self.backend.read(self.chunk_bytes) {
            Ok(Some(chunk)) => chunk,
            Ok(None) => {
                self.ended = true;
                self.session.stop()?;
                return Ok(Feed::Stopped);
            }
            Err(code) => {
                self.ended = true;
                let error = self
                    .session
                    .adapter_failure(self.session.generation(), code)
                    .unwrap_err();
                let _ = self.session.stop();
                return Err(error);
            }
        };
        let frames = chunk.len()
            / (usize::from(self.session.plan().channels)
                * sample_bytes(self.session.plan().format)?);
        if let Err(error) = self
            .session
            .callback_software_chunk(self.session.generation(), &chunk)
            .and_then(|()| self.session.drain().map(|_| ()))
        {
            self.ended = true;
            let _ = self.session.stop();
            return Err(error);
        }
        Ok(Feed::Frames(frames))
    }

    pub fn stop(&mut self) -> Result<(), CaptureError> {
        if self.owner != std::thread::current().id() {
            return Err(CaptureError::WrongThread);
        }
        self.ended = true;
        self.session.stop()
    }

    pub fn cancel(&mut self) -> Result<(), CaptureError> {
        if self.owner != std::thread::current().id() {
            return Err(CaptureError::WrongThread);
        }
        self.ended = true;
        self.session.cancel()
    }
}

struct PcmBytes {
    clock: (u32, u32),
    format: SampleFormat,
    channels: u8,
    bytes: Vec<u8>,
    cursor: usize,
    fail_after_chunks: Option<usize>,
    chunks: usize,
}

impl PcmBytes {
    fn new(
        clock: (u32, u32),
        format: SampleFormat,
        channels: u8,
        bytes: Vec<u8>,
    ) -> Result<Self, CaptureError> {
        if clock.0 == 0 || clock.1 == 0 {
            return Err(CaptureError::InvalidClock);
        }
        let sample_bytes = sample_bytes(format)?;
        if channels == 0 || channels > crate::recording::capture::MAX_CHANNELS {
            return Err(CaptureError::InvalidChannels);
        }
        if bytes.len() as u64 > TAKE_BYTES_CEILING {
            return Err(CaptureError::Take(crate::recording::TakeError::CapExceeded));
        }
        if !bytes
            .len()
            .is_multiple_of(usize::from(channels) * sample_bytes)
        {
            return Err(CaptureError::MisalignedChunk);
        }
        Ok(Self {
            clock,
            format,
            channels,
            bytes,
            cursor: 0,
            fail_after_chunks: None,
            chunks: 0,
        })
    }

    fn read(&mut self, max_bytes: usize) -> Result<Option<Vec<u8>>, i32> {
        if max_bytes == 0
            || max_bytes > STREAM_CHUNK_BYTES_MAX
            || !max_bytes.is_multiple_of(
                usize::from(self.channels) * sample_bytes(self.format).map_err(|_| -2)?,
            )
        {
            return Err(-2);
        }
        if self.fail_after_chunks == Some(self.chunks) {
            return Err(-1);
        }
        if self.cursor == self.bytes.len() {
            return Ok(None);
        }
        let end = self.cursor.saturating_add(max_bytes).min(self.bytes.len());
        let chunk = self.bytes[self.cursor..end].to_vec();
        self.cursor = end;
        self.chunks += 1;
        Ok(Some(chunk))
    }
}

/// An explicitly injected synthetic byte sequence, never a physical interface.
pub struct FakeBackend(PcmBytes);
impl FakeBackend {
    pub fn new(rate_hz: u32, channels: u8, pcm: Vec<u8>) -> Result<Self, CaptureError> {
        Self::new_format((rate_hz, 1), SampleFormat::S16Le, channels, pcm)
    }
    pub fn new_format(
        clock: (u32, u32),
        format: SampleFormat,
        channels: u8,
        pcm: Vec<u8>,
    ) -> Result<Self, CaptureError> {
        PcmBytes::new(clock, format, channels, pcm).map(Self)
    }
    /// Inject an offline terminal source error after the specified chunks.
    pub fn fail_after(mut self, chunks: usize) -> Self {
        self.0.fail_after_chunks = Some(chunks);
        self
    }
}
impl sealed::Sealed for FakeBackend {}
impl HostAudioBackend for FakeBackend {
    fn identity(&self) -> InterfaceIdentity {
        InterfaceIdentity::SoftwareSynthetic
    }
    fn clock(&self) -> (u32, u32) {
        self.0.clock
    }
    fn format(&self) -> SampleFormat {
        self.0.format
    }
    fn channels(&self) -> u8 {
        self.0.channels
    }
    fn read(&mut self, max_bytes: usize) -> Result<Option<Vec<u8>>, i32> {
        self.0.read(max_bytes)
    }
}

/// A decoded, already-supplied WAV; this backend never opens a file or device.
pub struct FileBackend(PcmBytes);
impl FileBackend {
    pub fn from_wav(bytes: &[u8]) -> Result<Self, CaptureError> {
        let WavPcm {
            sample_rate_hz,
            data,
        } = parse_wav(bytes)?;
        PcmBytes::new((sample_rate_hz, 1), SampleFormat::S16Le, 2, data).map(Self)
    }
}
impl sealed::Sealed for FileBackend {}
impl HostAudioBackend for FileBackend {
    fn identity(&self) -> InterfaceIdentity {
        InterfaceIdentity::SoftwareFile
    }
    fn clock(&self) -> (u32, u32) {
        self.0.clock
    }
    fn format(&self) -> SampleFormat {
        self.0.format
    }
    fn channels(&self) -> u8 {
        self.0.channels
    }
    fn read(&mut self, max_bytes: usize) -> Result<Option<Vec<u8>>, i32> {
        self.0.read(max_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pod_audio::RecordRoute;
    use crate::recording::capture::ChannelMap;
    use crate::recording::{Phase, write_wav};

    fn plan(file: bool, channels: u8, map: ChannelMap, cap: u64) -> ValidatedPlan {
        if file {
            ValidatedPlan::software_file(44_100, channels, map, cap).unwrap()
        } else {
            ValidatedPlan::software_synthetic(
                44_100,
                channels,
                map,
                RecordRoute::SendProcessedGuitar,
                cap,
            )
            .unwrap()
        }
    }
    fn stereo() -> ChannelMap {
        ChannelMap { left: 0, right: 1 }
    }

    #[test]
    fn file_pcm_runs_bounded_chunks_through_the_real_queue_and_non_overwriting_save() {
        let pcm = vec![1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0];
        let wav = write_wav(44_100, &pcm).unwrap();
        let planned = PlannedStream::new(plan(true, 2, stereo(), 128), 2).unwrap();
        assert_eq!(planned.contract().clock, (44_100, 1));
        let prepared = planned
            .prepare(FileBackend::from_wav(&wav).unwrap())
            .unwrap();
        let mut stream = prepared.start(42).unwrap();
        assert_eq!(stream.feed(), Ok(Feed::Frames(2)));
        assert_eq!(stream.feed(), Ok(Feed::Frames(1)));
        assert_eq!(stream.feed(), Ok(Feed::Stopped));
        assert_eq!(stream.feed(), Ok(Feed::Stopped));
        assert_eq!(stream.session().take().phase(), Phase::Stopped);
        assert_eq!(stream.session().take().pcm(), pcm);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("take.wav");
        stream.session().take().save(&path).unwrap();
        assert!(stream.session().take().save(&path).is_err());
        assert_eq!(
            crate::recording::parse_wav(&std::fs::read(path).unwrap())
                .unwrap()
                .data,
            pcm
        );
    }

    #[test]
    fn fake_preserves_channel_map_and_retains_terminal_error() {
        let source = vec![1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0];
        let plan = plan(false, 3, ChannelMap { left: 2, right: 0 }, 128);
        let backend = FakeBackend::new(44_100, 3, source).unwrap().fail_after(1);
        let mut stream = PlannedStream::new(plan, 1)
            .unwrap()
            .prepare(backend)
            .unwrap()
            .start(7)
            .unwrap();
        assert_eq!(stream.feed(), Ok(Feed::Frames(1)));
        assert_eq!(stream.feed(), Err(CaptureError::AdapterFailure(-1)));
        assert_eq!(stream.feed(), Err(CaptureError::AdapterFailure(-1)));
        assert_eq!(stream.session().take().pcm(), &[3, 0, 1, 0]);
        assert_eq!(
            stream.session().retained_error(),
            Some(CaptureError::AdapterFailure(-1))
        );
        assert_eq!(stream.session().take().phase(), Phase::Stopped);
    }

    #[test]
    fn prepare_rejects_source_identity_clock_channels_and_unbounded_chunks() {
        let wav = write_wav(44_100, &[0, 0, 0, 0]).unwrap();
        assert!(matches!(
            PlannedStream::new(plan(false, 2, stereo(), 128), 1)
                .unwrap()
                .prepare(FileBackend::from_wav(&wav).unwrap()),
            Err(CaptureError::ForgedOrChangedRoute)
        ));
        assert!(matches!(
            PlannedStream::new(plan(false, 2, stereo(), 128), 1)
                .unwrap()
                .prepare(FakeBackend::new(48_000, 2, vec![]).unwrap()),
            Err(CaptureError::InvalidClock)
        ));
        assert!(matches!(
            PlannedStream::new(plan(false, 2, stereo(), 128), 1)
                .unwrap()
                .prepare(FakeBackend::new(44_100, 3, vec![]).unwrap()),
            Err(CaptureError::InvalidChannels)
        ));
        assert!(PlannedStream::new(plan(false, 2, stereo(), 128), 0).is_err());
        assert!(PlannedStream::new(plan(false, 2, stereo(), 128), usize::MAX).is_err());
        assert!(FileBackend::from_wav(b"not a WAV").is_err());
        assert!(FakeBackend::new(44_100, 2, vec![1]).is_err());
        assert!(crate::rig::LIVE_BACKEND_INITIALIZER.is_none());
    }

    #[test]
    fn rejects_native_and_accepts_exact_software_clock() {
        use crate::rig::ProductProfile;
        use crate::rig::audio::{
            CONTRACT, EndpointUse, Platform, Registry, Request, RuntimeState, SourceRole,
        };
        let registry = Registry::frozen().unwrap();
        let row = registry
            .rows()
            .iter()
            .find(|row| row.name == "PODxt Live" && row.role == SourceRole::Bridge)
            .unwrap()
            .ordinal;
        let request = Request {
            capture_row: row,
            capture_profile: ProductProfile::PodxtLive,
            connected_instrument: None,
            platform: Platform::Linux,
            state: RuntimeState::Normal,
            endpoint_use: EndpointUse::Capture,
            contract: CONTRACT,
            installed_revision: None,
            channels: 2,
            clock: (78_125, 2),
            format: SampleFormat::S24ThreeByteLe,
        };
        let native =
            ValidatedPlan::native_podxt(&registry, request, RecordRoute::SendProcessedGuitar, 128)
                .unwrap();
        assert!(matches!(
            PlannedStream::new(native, 1),
            Err(CaptureError::ForgedOrChangedRoute)
        ));
        let exact =
            ValidatedPlan::software_synthetic_podxt_clock(RecordRoute::SendProcessedGuitar, 128)
                .unwrap();
        assert!(PlannedStream::new(exact, 1).is_ok());
    }

    #[test]
    fn exact_pod_clock_s24_sources_run_through_capture() {
        for (format, bytes) in [
            (SampleFormat::S24ThreeByteLe, vec![1, 2, 3, 4, 5, 6]),
            (SampleFormat::S24In32Le, vec![1, 2, 3, 0, 4, 5, 6, 0]),
        ] {
            let plan = ValidatedPlan::software_synthetic_podxt_format(
                format,
                RecordRoute::SendProcessedGuitar,
                128,
            )
            .unwrap();
            let source = FakeBackend::new_format((78_125, 2), format, 2, bytes.repeat(12)).unwrap();
            let mut stream = PlannedStream::new(plan, 11)
                .unwrap()
                .prepare(source)
                .unwrap()
                .start(3)
                .unwrap();
            assert_eq!(stream.feed(), Ok(Feed::Frames(11)));
            assert_eq!(stream.feed(), Ok(Feed::Frames(1)));
            assert_eq!(stream.feed(), Ok(Feed::Stopped));
            assert_eq!(stream.session().take().pcm(), [1, 2, 3, 4, 5, 6].repeat(12));
            assert_eq!(stream.session().plan().clock, (78_125, 2));
        }
        let plan =
            ValidatedPlan::software_synthetic_podxt_clock(RecordRoute::SendProcessedGuitar, 128)
                .unwrap();
        let wrong =
            FakeBackend::new_format((39_062, 1), SampleFormat::S24ThreeByteLe, 2, vec![]).unwrap();
        assert!(matches!(
            PlannedStream::new(plan, 1).unwrap().prepare(wrong),
            Err(CaptureError::InvalidClock)
        ));
    }

    #[test]
    fn wrong_thread_cannot_consume_or_stop_the_source() {
        let backend = FakeBackend::new(44_100, 2, vec![1, 0, 2, 0]).unwrap();
        let stream = PlannedStream::new(plan(false, 2, stereo(), 128), 1)
            .unwrap()
            .prepare(backend)
            .unwrap()
            .start(9)
            .unwrap();
        let mut stream = std::thread::spawn(move || {
            let mut stream = stream;
            assert_eq!(stream.feed(), Err(CaptureError::WrongThread));
            assert_eq!(stream.stop(), Err(CaptureError::WrongThread));
            assert_eq!(stream.cancel(), Err(CaptureError::WrongThread));
            stream
        })
        .join()
        .unwrap();
        assert_eq!(stream.feed(), Ok(Feed::Frames(1)));
        assert_eq!(stream.feed(), Ok(Feed::Stopped));
        assert_eq!(stream.session().take().pcm(), &[1, 0, 2, 0]);
    }

    #[test]
    fn explicit_stop_and_cancel_close_the_software_session() {
        let backend = || FakeBackend::new(44_100, 2, vec![1, 0, 2, 0]).unwrap();
        let start = || {
            PlannedStream::new(plan(false, 2, stereo(), 128), 1)
                .unwrap()
                .prepare(backend())
                .unwrap()
                .start(8)
                .unwrap()
        };
        let mut stopped = start();
        stopped.feed().unwrap();
        stopped.stop().unwrap();
        assert_eq!(stopped.feed(), Ok(Feed::Stopped));
        assert_eq!(stopped.session().take().phase(), Phase::Stopped);
        let mut cancelled = start();
        cancelled.feed().unwrap();
        cancelled.cancel().unwrap();
        assert_eq!(cancelled.session().take().phase(), Phase::Cancelled);
        assert!(cancelled.session().take().pcm().is_empty());
    }
}
