use super::*;
use crate::{
    hardware_gates::{podxt_recall_allows, run_podxt_recall},
    pod_preset::pod_variax_link,
    session_log::{
        Control, PodxtChannel, PodxtSyncEvidence as SyncEvidence, PodxtSyncReason as Reason,
        UiAction,
    },
};
use line6_devices::family::podxt::{self, EditorRecall, Location as Channel, TonePayload};

struct RecallPolicy;

impl GatePolicy for RecallPolicy {
    fn allows(&self, operation: Operation) -> bool {
        podxt_recall_allows(operation)
    }
}

fn log_channel(channel: Channel) -> PodxtChannel {
    PodxtChannel::new(channel.index() as u8).expect("recall accepts tone channels")
}

pub(super) fn select_channel<B: Backend>(
    request: &Request,
    target: Channel,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Report {
    let trace = trace.child(Endpoint::Podxt);
    let consent = request.yes && request.confirm;
    let selection = |disposition| trace.ui(Control::PodxtChannel, UiAction::Button, disposition);
    selection(if consent {
        Disposition::Accepted
    } else {
        Disposition::Blocked
    });
    let result = if consent {
        run_if_unlocked(Gate::OsDiscovery, || {
            run_podxt_recall(|| {
                let bridges = discover(&trace, inventory)?;
                let mut candidates = list(&bridges).units;
                let index = select(request, &candidates)?[0];
                let mut row = candidates.swap_remove(index);
                let result = trace.observe_device(|| {
                    let bridge = crate::cli_device::bridge_for(&bridges, index);
                    let location = bridge.location.as_ref().ok_or_else(|| {
                        Failure::refused(
                            bridge
                                .detail
                                .as_deref()
                                .unwrap_or("The device route is unavailable."),
                        )
                    })?;
                    let lease = backend.begin()?;
                    let stopping = || backend.stopping();
                    backend.with_link(
                        &lease,
                        location,
                        ProductProfile::PodxtLive,
                        &trace,
                        |link| {
                            let mut log = trace.clone();
                            let mut session = Session::new(link, &RecallPolicy, &mut log);
                            session.log_packets = false;
                            let identity =
                                verify_in(&mut session, ProductProfile::PodxtLive, &stopping)?;
                            publish_identity(
                                &mut row,
                                Evidence::from_identity(&identity, Family::Podxt),
                                None,
                            )?;
                            if stopping() {
                                return Err(Failure::cancelled());
                            }
                            podxt::select_channel(&mut session, target, stopping)
                                .map_err(incomplete)
                        },
                    )
                });
                let error = match result {
                    Ok(()) => {
                        row.state = State::Sent;
                        row.detail = Some(format!("Program Change sent for {}.", target.label()));
                        row.operations.push("device select podxt");
                        selection(Disposition::Applied);
                        None
                    }
                    Err(failure) => {
                        row.state = failure.state;
                        row.detail = Some(failure.detail);
                        selection(if failure.state == State::Cancelled {
                            Disposition::Cancelled
                        } else {
                            Disposition::Failed
                        });
                        Some("Channel selection stopped. See the unit result.".into())
                    }
                };
                Ok(Report {
                    units: vec![row],
                    error,
                })
            })
        })
        .unwrap_or_else(|error| Report::failed(CommandError::refused(error)))
    } else {
        Report::failed(CommandError::refused(PODXT_SELECT_CONSENT))
    };
    trace.finished(result.error.is_none());
    result
}

pub(super) fn run<B: Backend>(
    request: &Request,
    target: Channel,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Report {
    let trace = trace.child(Endpoint::Podxt);
    let sync =
        |reason, evidence| trace.podxt_sync(None, log_channel(target), reason, evidence, None);
    sync(Reason::Requested, SyncEvidence::None);
    if !request.yes || !request.confirm {
        trace.ui(
            Control::PodxtChannel,
            UiAction::Button,
            Disposition::Blocked,
        );
        trace.podxt_action(
            crate::session_log::PodxtAction::CancelChannelSwitch,
            Disposition::Cancelled,
        );
        sync(Reason::Cancelled, SyncEvidence::None);
        trace.finished(false);
        return Report::failed(CommandError::refused(RECALL_CONSENT));
    }
    trace.ui(
        Control::PodxtChannel,
        UiAction::Button,
        Disposition::Accepted,
    );
    sync(Reason::Confirmed, SyncEvidence::None);

    let result = run_if_unlocked(Gate::OsDiscovery, || {
        run_podxt_recall(|| {
            let bridges = discover(&trace, inventory)?;
            let mut candidates = list(&bridges).units;
            let index = select(request, &candidates)?[0];
            let mut row = candidates.swap_remove(index);
            let bridge = crate::cli_device::bridge_for(&bridges, index);
            let result = trace.observe_device(|| {
                let location = bridge.location.as_ref().ok_or_else(|| {
                    Failure::refused(
                        bridge
                            .detail
                            .as_deref()
                            .unwrap_or("The device route is unavailable."),
                    )
                })?;
                let lease = backend.begin()?;
                let stopping = || backend.stopping();
                if stopping() {
                    return Err(Failure::cancelled());
                }
                let result = backend.with_link(
                    &lease,
                    location,
                    ProductProfile::PodxtLive,
                    &trace,
                    |link| {
                        recall_on(
                            link,
                            target,
                            request.discard_playing_edits,
                            &stopping,
                            &mut row,
                            &trace,
                            &RecallPolicy,
                        )
                    },
                )?;
                if stopping() {
                    return Err(cancelled_recall());
                }
                Ok(result)
            });
            let error = match result {
                Ok(recall) => {
                    row.recall = Some(recall);
                    row.state = State::Verified;
                    row.detail = None;
                    row.operations.push("device recall podxt");
                    sync(Reason::Verified, SyncEvidence::CheckedRelease);
                    trace.ui(
                        Control::PodxtChannel,
                        UiAction::Button,
                        Disposition::Applied,
                    );
                    None
                }
                Err(failure) => {
                    row.state = failure.state;
                    row.detail = Some(failure.detail);
                    let reason = if failure.state == State::Cancelled {
                        trace
                            .podxt_action(PodxtAction::CancelChannelSwitch, Disposition::Cancelled);
                        Reason::Cancelled
                    } else {
                        Reason::Failed
                    };
                    sync(reason, SyncEvidence::None);
                    Some("Channel recall stopped. See the unit result.".into())
                }
            };
            Ok(Report {
                units: vec![row],
                error,
            })
        })
    });
    if result.is_err() {
        sync(Reason::Failed, SyncEvidence::None);
    }
    let report = result.unwrap_or_else(|detail| Report::failed(admission_error(detail)));
    trace.finished(report.error.is_none());
    report
}

pub(super) fn recall_on(
    link: &mut dyn Link,
    target: Channel,
    discard_playing_edits: bool,
    stopping: &dyn Fn() -> bool,
    row: &mut UnitReport,
    trace: &Trace,
    policy: &dyn GatePolicy,
) -> Result<Recall, Failure> {
    if !policy.allows(Operation::PodxtChannelSwitch) {
        return Err(Failure::refused("PODxt Live channel recall is locked."));
    }
    let mut log = trace.clone();
    let mut session = Session::new(link, policy, &mut log);
    let identity = match verify_podxt(&mut session, stopping) {
        _ if stopping() => return Err(Failure::cancelled()),
        Ok(Some(identity)) => identity,
        Ok(None) => return Err(incomplete("No complete PODxt identity reply arrived.")),
        Err(error) => return Err(incomplete(error)),
    };
    publish_identity(row, Evidence::from_identity(&identity, Family::Podxt), None)?;

    let mut observe = |observation: podxt::RecallObservation<'_>| {
        let (source, reason, evidence) = match observation {
            podxt::RecallObservation::Comparison {
                source,
                matches_saved,
                ..
            } => (
                source,
                if matches_saved {
                    Reason::Verified
                } else {
                    Reason::PendingEdits
                },
                SyncEvidence::AddressedSlot,
            ),
            podxt::RecallObservation::Readback { source, verified } => (
                source,
                if verified {
                    Reason::Verified
                } else {
                    Reason::Failed
                },
                SyncEvidence::VerifiedPlaying,
            ),
        };
        trace.podxt_sync(
            Some(log_channel(source)),
            log_channel(target),
            reason,
            evidence,
            None,
        );
    };
    let mut recall = |confirmation: Option<&podxt::RecallConfirmation>| {
        podxt::recall_live_channel_observed(
            &mut session,
            target,
            confirmation,
            None,
            stopping,
            Some(&mut observe),
        )
    };
    let result = match recall(None) {
        Ok(EditorRecall::ConfirmationRequired(confirmation))
            if discard_playing_edits && !stopping() =>
        {
            trace.podxt_action(PodxtAction::ConfirmChannelSwitch, Disposition::Accepted);
            trace.podxt_sync(
                Some(log_channel(confirmation.playing().channel)),
                log_channel(target),
                Reason::Confirmed,
                SyncEvidence::VerifiedPlaying,
                None,
            );
            // The GUI's confirmation revalidates this exact source, packs and
            // destination on the same attachment immediately before switching.
            recall(Some(&confirmation))
        }
        result => result,
    };
    let playing = match result {
        _ if stopping() => return Err(cancelled_recall()),
        Ok(EditorRecall::Playing(playing)) => playing,
        Ok(EditorRecall::ConfirmationExpired(playing)) => {
            trace.podxt_sync(
                Some(log_channel(playing.channel)),
                log_channel(target),
                Reason::Expired,
                SyncEvidence::VerifiedPlaying,
                None,
            );
            return Err(Failure::refused(
                "The recall choice expired. Select the channel again.",
            ));
        }
        Ok(EditorRecall::ConfirmationRequired(_)) => {
            return Err(Failure::refused(
                "The playing tone has unsaved edits. No channel switch was sent.",
            ));
        }
        Err(error) => return Err(incomplete(error)),
    };
    let payload =
        TonePayload::from_dump(&playing.tone).map_err(|error| incomplete(error.to_string()))?;
    Ok(Recall {
        channel: playing.channel.label(),
        tone: playing.tone.name(),
        linked_variax: pod_variax_link(payload.as_bytes()).label,
    })
}

fn cancelled_recall() -> Failure {
    Failure {
        state: State::Cancelled,
        detail: "Channel recall cancelled. Check the playing channel before trying again.".into(),
    }
}
