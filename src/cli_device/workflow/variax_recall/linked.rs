use super::*;
use crate::{
    pod_preset::pod_variax_link,
    session_log::{
        Control, PodxtChannel, PodxtSyncEvidence as SyncEvidence, PodxtSyncReason as Reason,
        UiAction,
    },
};
use line6_devices::family::podxt::{
    self, EditBuffer, EditorBuffer, EditorRecall, Location as Channel, RecallComparison,
    RecallObservation, TonePayload,
};
use std::cell::Cell;

struct LinkedPolicy;

impl GatePolicy for LinkedPolicy {
    fn allows(&self, operation: Operation) -> bool {
        match operation {
            Operation::VariaxIdentity => !is_locked(Gate::IdentityRequest),
            Operation::VariaxRead => !is_locked(Gate::CurrentSettingsRead),
            _ => crate::hardware_gates::podxt_recall_allows(operation),
        }
    }
}

// Independent guitar metadata expectations documented by the linked-channel
// probe. The PODxt link field alone cannot verify a guitar recall.
struct Model {
    name: &'static str,
    body: i32,
}

fn linked_model(tone: &EditBuffer) -> Result<Model, Failure> {
    let payload = TonePayload::from_dump(tone).map_err(incomplete)?;
    let link = pod_variax_link(payload.as_bytes());
    let (name, body) = match (link.family, link.model) {
        (0, 10) => ("T-Model-1", 0x0310_0000),
        (0, 35) => ("Chime-1", 0x0310_000c),
        _ => {
            return Err(Failure::refused(
                "This channel has no linked Variax model with independent guitar readback evidence.",
            ));
        }
    };
    Ok(Model { name, body })
}

impl Model {
    fn matches(self, guitar: &variax::PresetMetadata) -> bool {
        guitar.name == self.name
            && guitar.parameters.get("body_model")
                == Some(&variax::ParameterValue::Integer(self.body))
    }
}

struct ReturnPoint {
    channel: Channel,
    tone: EditBuffer,
    destination: EditBuffer,
}

struct Rig<'a, B: Backend> {
    backend: &'a B,
    lease: &'a B::Lease,
    location: &'a Location,
    guitar_trace: &'a Trace,
    pod_trace: Trace,
    returning: bool,
}

pub(super) fn recall<B: Backend>(
    backend: &B,
    lease: &B::Lease,
    location: &Location,
    target: Channel,
    row: &mut UnitReport,
    trace: &Trace,
) -> Result<VariaxRecall, Failure> {
    let rig = Rig {
        backend,
        lease,
        location,
        guitar_trace: trace,
        pod_trace: trace.child(Endpoint::Podxt),
        returning: false,
    };
    rig.pod_trace.ui(
        Control::PodxtChannel,
        UiAction::Button,
        Disposition::Accepted,
    );
    rig.sync(None, target, Reason::Confirmed, SyncEvidence::None);
    let result = rig.recall(target, row);
    let (reason, evidence) = match &result {
        Ok(_) => (Reason::Verified, SyncEvidence::CheckedRelease),
        Err(error) if error.state == State::Cancelled => (Reason::Cancelled, SyncEvidence::None),
        Err(_) => (Reason::Failed, SyncEvidence::None),
    };
    rig.sync(None, target, reason, evidence);
    rig.pod_trace.finished(result.is_ok());
    result
}

impl<B: Backend> Rig<'_, B> {
    fn recall(&self, target: Channel, row: &mut UnitReport) -> Result<VariaxRecall, Failure> {
        let stopping = || self.backend.stopping();
        let identity =
            self.with_pod(|link| verify_on(link, ProductProfile::PodxtLive, &stopping))?;
        if let Some(notice) = FirmwareNotice::podxt(&identity) {
            return Err(unverified_bridge(notice));
        }
        let baseline = self.read_guitar(&stopping, row)?;
        let mut return_point = None;
        let mut expected = None;
        let selected = self.select(target, &stopping, |channel, playing, destination| {
            let source = linked_model(playing)?;
            let goal = linked_model(destination)?;
            if !source.matches(&baseline) {
                return Err(Failure::refused(
                    "The guitar does not match the active PODxt channel's saved link. Check the playing model and resolve any edits before recall.",
                ));
            }
            if channel != target {
                return_point = Some(ReturnPoint {
                    channel,
                    tone: playing.clone(),
                    destination: destination.clone(),
                });
            }
            expected = Some(goal);
            Ok(())
        });
        let result = selected.and_then(|playing| {
            if return_point
                .as_ref()
                .is_some_and(|point| !same_saved(&playing.tone, &point.destination))
            {
                return Err(incomplete(
                    "The recalled PODxt tone differs from the checked destination.",
                ));
            }
            let expected = expected.expect("selection passed the linked check");
            let actual = if return_point.is_some() {
                self.backend.settle_linked_recall(&stopping);
                self.read_guitar(&stopping, row)?
            } else {
                baseline.clone()
            };
            if stopping() {
                return Err(Failure::cancelled());
            }
            if !expected.matches(&actual) {
                return Err(incomplete(
                    "The guitar did not verify the requested linked model.",
                ));
            }
            Ok(VariaxRecall::Linked {
                channel: playing.channel.label(),
                model: actual.name,
            })
        });
        match (result, return_point) {
            (Err(failure), Some(point)) => {
                Err(self.return_after(failure, &point, target, &baseline, row))
            }
            (result, _) => result,
        }
    }

    fn return_after(
        &self,
        mut failure: Failure,
        point: &ReturnPoint,
        attempted: Channel,
        baseline: &variax::PresetMetadata,
        row: &mut UnitReport,
    ) -> Failure {
        if failure.state == State::CleanupFailed {
            failure
                .detail
                .push_str(" Return unavailable after failed checked release. Check both devices.");
            return failure;
        }

        // The operator already confirmed return. Ignore cancellation during
        // this single recovery attempt and refuse any intervening tone/edit.
        self.sync(
            Some(attempted),
            point.channel,
            Reason::Requested,
            SyncEvidence::None,
        );
        let recovery = Self {
            returning: true,
            pod_trace: self.pod_trace.clone(),
            ..*self
        };
        let returned = recovery
            .select(point.channel, &|| false, |channel, playing, saved| {
                let expected = if channel == attempted {
                    &point.destination
                } else {
                    &point.tone
                };
                if (channel == attempted || channel == point.channel)
                    && same_saved(playing, expected)
                    && same_saved(saved, &point.tone)
                {
                    Ok(())
                } else {
                    Err(Failure::refused(
                        "The playing or saved PODxt tone changed before return.",
                    ))
                }
            })
            .and_then(|playing| {
                if !same_saved(&playing.tone, &point.tone) {
                    return Err(incomplete(
                        "The returned PODxt tone differs from the original.",
                    ));
                }
                self.backend.settle_linked_recall(&|| false);
                let actual = recovery.read_guitar(&|| false, row)?;
                // Same comparison as the linked probe, excluding the live knob.
                if actual.raw[..61] != baseline.raw[..61] || actual.raw[65..] != baseline.raw[65..]
                {
                    return Err(incomplete(
                        "The returned guitar settings differ from the starting snapshot.",
                    ));
                }
                Ok(())
            });
        match returned {
            Ok(()) => {
                self.sync(
                    Some(attempted),
                    point.channel,
                    Reason::Verified,
                    SyncEvidence::CheckedRelease,
                );
                failure.detail.push_str(
                    " The original PODxt channel and guitar settings were verified after return.",
                );
            }
            Err(error) => {
                self.sync(
                    Some(attempted),
                    point.channel,
                    Reason::Failed,
                    SyncEvidence::None,
                );
                if error.state == State::CleanupFailed {
                    failure.state = State::CleanupFailed;
                }
                failure.detail.push_str(&format!(
                    " Return could not be verified: {} Check both devices.",
                    error.detail
                ));
            }
        }
        failure
    }

    fn select(
        &self,
        target: Channel,
        stopping: &dyn Fn() -> bool,
        check: impl FnOnce(Channel, &EditBuffer, &EditBuffer) -> Result<(), Failure>,
    ) -> Result<EditorBuffer, Failure> {
        self.with_pod(|link| {
            let mut log = self.pod_trace.clone();
            let mut session = Session::new(link, &LinkedPolicy, &mut log);
            let mut rejection = None;
            let mut observe = |observation: RecallObservation<'_>| match observation {
                RecallObservation::Comparison {
                    source,
                    matches_saved,
                    ..
                } => {
                    self.sync(
                        Some(source),
                        target,
                        if matches_saved {
                            Reason::Verified
                        } else {
                            Reason::PendingEdits
                        },
                        SyncEvidence::AddressedSlot,
                    );
                }
                RecallObservation::Readback { source, verified } => {
                    self.sync(
                        Some(source),
                        target,
                        if verified {
                            Reason::Verified
                        } else {
                            Reason::Failed
                        },
                        SyncEvidence::VerifiedPlaying,
                    );
                }
            };
            let result = podxt::recall_live_channel_checked(
                &mut session,
                target,
                None,
                None,
                stopping,
                Some(&mut observe),
                |channel, playing, destination| {
                    if let Err(failure) = check(channel, playing, destination) {
                        rejection = Some(failure);
                        return Err("Linked channel preflight refused.".into());
                    }
                    Ok(())
                },
            );
            match result {
                _ if stopping() => Err(Failure::cancelled()),
                Ok(EditorRecall::Playing(playing)) => Ok(playing),
                Ok(
                    EditorRecall::ConfirmationRequired(_) | EditorRecall::ConfirmationExpired(_),
                ) => Err(Failure::refused(
                    "The PODxt playing tone has unsaved edits. No channel switch was sent.",
                )),
                Err(error) => Err(rejection.unwrap_or_else(|| incomplete(error))),
            }
        })
    }

    fn with_pod<T>(
        &self,
        run: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        self.pod_trace
            .observe_device(|| self.with_link(ProductProfile::PodxtLive, &self.pod_trace, run))
    }

    fn read_guitar(
        &self,
        stopping: &dyn Fn() -> bool,
        row: &mut UnitReport,
    ) -> Result<variax::PresetMetadata, Failure> {
        if stopping() {
            return Err(Failure::cancelled());
        }
        self.guitar_trace.observe_device(|| {
            self.with_link(ProductProfile::Variax600, self.guitar_trace, |link| {
                let mut log = self.guitar_trace.clone();
                let mut session = Session::new(link, &LinkedPolicy, &mut log);
                let mut reported = None;
                let cleanup_failed = Cell::new(false);
                let result = variax::read_current_cancellable(
                    &mut session,
                    stopping,
                    || cleanup_failed.set(true),
                    |identity| {
                        reported = Some(identity.clone());
                        variax::procedures::check_identity(identity)
                    },
                );
                if let Err(detail) = &result
                    && cleanup_failed.get()
                {
                    return Err(Failure {
                        state: State::CleanupFailed,
                        detail: detail.clone(),
                    });
                }
                if stopping() {
                    return Err(Failure::cancelled());
                }
                if let Some(identity) = reported {
                    publish_identity(
                        row,
                        Evidence::from_identity(&identity, Family::Variax),
                        None,
                    )?;
                }
                result.map(|preset| preset.metadata).map_err(incomplete)
            })
        })
    }

    fn with_link<T>(
        &self,
        profile: ProductProfile,
        trace: &Trace,
        call: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        if self.returning {
            self.backend
                .with_return_link(self.lease, self.location, profile, trace, call)
        } else {
            self.backend
                .with_link(self.lease, self.location, profile, trace, call)
        }
    }

    fn sync(&self, from: Option<Channel>, target: Channel, reason: Reason, evidence: SyncEvidence) {
        let channel =
            |value: Channel| PodxtChannel::new(value.index() as u8).expect("tone channel");
        self.pod_trace
            .podxt_sync(from.map(channel), channel(target), reason, evidence, None);
    }
}

fn same_saved(actual: &EditBuffer, expected: &EditBuffer) -> bool {
    let compare = RecallComparison::between(actual, expected);
    !compare.has_name_or_control_difference() && compare.opaque_offsets.is_empty()
}
