//! One retained PODxt session on the shared ordered receiver.

use super::{Failure, State, Trace};
use crate::{
    attachment_key::AttachmentKey,
    hardware_gates::PodxtEditorWrite,
    podxt_ordered::{AfterExchange, ChannelGeneration, RetainedLifecycle, StandaloneIngress},
};
use line6_devices::{
    family::podxt::{EditorBuffer, controls::direct_edit},
    session::{Link, Session},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

/// The current playing buffer and the sole ordered route for one Live session.
pub(in crate::cli_device) struct LiveHandle {
    pub initial: EditorBuffer,
    pub generation: Option<ChannelGeneration>,
    ingress: Arc<StandaloneIngress>,
    attachment: AttachmentKey,
    trace: Trace,
}

impl LiveHandle {
    /// Submit a direct edit only against the generation of its observed buffer.
    pub fn submit<T: Send + 'static>(
        &self,
        generation: ChannelGeneration,
        run: impl FnOnce(&mut Session<'_, &mut dyn Link>) -> Result<T, String> + Send + 'static,
    ) -> Result<T, Failure> {
        direct_edit::admission().map_err(Failure::refused)?;
        PodxtEditorWrite::run(|| {
            let ticket = self
                .ingress
                .ordered
                .submit_guarded_retained(
                    generation.clone(),
                    PodxtEditorWrite,
                    Some(self.trace.clone()),
                    move |session, _| run(session).map(AfterExchange::Retain),
                )
                .ok_or_else(|| "The retained PODxt receiver is unavailable.".to_string())?;
            loop {
                match ticket.try_result() {
                    Err(mpsc::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(10)),
                    Err(mpsc::TryRecvError::Disconnected) | Ok(None) => {
                        return Err("The retained PODxt receiver stopped before completion.".into());
                    }
                    Ok(Some(result)) => {
                        let value = result?;
                        if self
                            .ingress
                            .ordered
                            .channel_generation(&self.attachment)
                            .as_ref()
                            != Some(&generation)
                        {
                            return Err(
                                "The PODxt channel or attachment changed before completion.".into(),
                            );
                        }
                        return Ok(value);
                    }
                }
            }
        })
        .map_err(|detail| Failure {
            state: State::Incomplete,
            detail,
        })
    }
}

struct StopOnDrop<'a>(&'a AtomicBool);
impl Drop for StopOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Hold a caller-owned native link and its lease through the entire callback.
pub(in crate::cli_device) fn with_owned_link<L, T>(
    attachment: AttachmentKey,
    link: L,
    trace: &Trace,
    stopped: impl Fn() -> bool + Sync,
    revalidate: impl Fn() -> Result<(), String> + Send,
    finish: impl FnOnce(L) -> Result<(), String> + Send,
    session: impl FnOnce(&LiveHandle) -> Result<T, Failure>,
) -> Result<T, Failure>
where
    L: Link + Send,
{
    let ingress = Arc::new(StandaloneIngress::new(trace.clone()));
    let stop = AtomicBool::new(false);
    let cleanup_failed = AtomicBool::new(false);
    let (ready, initial) = mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        let worker_ingress = Arc::clone(&ingress);
        let worker_attachment = attachment.clone();
        let stop_ref = &stop;
        let cleanup_ref = &cleanup_failed;
        let stopped_ref = &stopped;
        let worker = scope.spawn(move || {
            worker_ingress.run_verified_live(
                &worker_attachment,
                link,
                RetainedLifecycle {
                    cancelled: || stop_ref.load(Ordering::Acquire) || stopped_ref(),
                    yield_requested: || false,
                    revalidate,
                    finish: |link| {
                        let result = finish(link);
                        cleanup_ref.store(result.is_err(), Ordering::Release);
                        result
                    },
                },
                |buffer, generation| {
                    ready
                        .send((buffer, generation))
                        .map_err(|_| "The Live caller stopped before the initial read.".to_string())
                },
            )
        });
        let stop_on_drop = StopOnDrop(&stop);
        let result = match initial.recv() {
            Ok((initial, generation)) => session(&LiveHandle {
                initial,
                generation,
                ingress: Arc::clone(&ingress),
                attachment: attachment.clone(),
                trace: trace.clone(),
            }),
            Err(_) => Err(Failure::refused(
                "The retained PODxt session could not start.",
            )),
        };
        drop(stop_on_drop);
        let outcome = worker
            .join()
            .unwrap_or_else(|_| Err("The retained PODxt worker panicked.".into()));
        match (result, outcome) {
            (Ok(value), Ok(())) => Ok(value),
            (Err(error), Ok(())) => Err(error),
            (prior, Err(detail)) => Err(Failure {
                state: if cleanup_failed.load(Ordering::Acquire) {
                    State::CleanupFailed
                } else {
                    State::Incomplete
                },
                detail: match prior {
                    Ok(_) => detail,
                    Err(error) => format!("{} {detail}", error.detail),
                },
            }),
        }
    })
}
