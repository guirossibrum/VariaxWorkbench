//! Typed presentation, route ownership and timed connection checks.

use std::time::Duration;

use serde::Serialize;

use super::{ConnectionReason, ConnectionRoute, Event, Operation, OperationId, Severity, millis};

/// The status branch painted on a connection card. Dynamic labels and detail
/// strings are private. Counts come from the selected library read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ConnectionCardState {
    Checking,
    Connected,
    PresenceUnverified,
    IdentityUnverified,
    IdentityBusy,
    FirmwareUnverified,
    Unsupported,
    AwaitingConsent,
    Skipped,
    Waiting { resource_named: bool },
    SyncProgress { done: usize, total: usize },
    SyncComplete,
    SessionLibraryReused,
    SyncFailed,
    Disconnected,
}

/// The contested resource can span more than one logical device or route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteResource {
    ForegroundIntent,
    RigLease,
    NativeLink,
    LibraryDownload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RouteUse {
    Waiting {
        reason: ConnectionReason,
    },
    Acquired {
        wait_ms: u64,
    },
    NotAcquired {
        reason: ConnectionReason,
        wait_ms: u64,
    },
    Yielded {
        reason: ConnectionReason,
    },
    Released,
    ReleaseUnverified,
}

impl RouteUse {
    pub fn acquired(wait: Duration) -> Self {
        Self::Acquired {
            wait_ms: millis(wait),
        }
    }

    pub fn not_acquired(reason: ConnectionReason, wait: Duration) -> Self {
        Self::NotAcquired {
            reason,
            wait_ms: millis(wait),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimedCheckPurpose {
    AttachmentPresence,
    VariaxIdentity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum TimedCheckOutcome {
    Started,
    Verified,
    Unverified { reason: ConnectionReason },
    Skipped { reason: ConnectionReason },
    Cancelled { reason: ConnectionReason },
}

impl Operation {
    /// Record a card's visible status following presentation precedence.
    /// Card IDs and generations are process-local counters.
    pub fn connection_card(
        &self,
        card: u64,
        generation: u64,
        upstream_card: Option<u64>,
        state: ConnectionCardState,
    ) {
        self.record(
            if matches!(state, ConnectionCardState::SyncProgress { .. }) {
                Severity::Debug
            } else {
                Severity::Info
            },
            Event::ConnectionCard {
                card,
                generation,
                upstream_card,
                state,
            },
        );
    }

    /// The operation is the requester while waiting and the owner after
    /// acquisition. Pass the blocking holder only when observed by the caller.
    pub fn route_use(
        &self,
        route: ConnectionRoute,
        resource: RouteResource,
        transition: RouteUse,
        holder: Option<&Operation>,
    ) {
        let severity = match transition {
            RouteUse::ReleaseUnverified => Severity::Warn,
            RouteUse::NotAcquired { .. } => Severity::Warn,
            _ => Severity::Info,
        };
        self.record(
            severity,
            Event::RouteUse {
                route,
                resource,
                transition,
                holder_operation: holder.and_then(|holder| self.related_operation(holder)),
            },
        );
    }

    /// Report what the timed check established. A worker that cannot run a
    /// check reports that decision without claiming verification failed.
    pub fn timed_check(
        &self,
        route: ConnectionRoute,
        purpose: TimedCheckPurpose,
        outcome: TimedCheckOutcome,
        duration: Option<Duration>,
    ) {
        self.record(
            match outcome {
                TimedCheckOutcome::Unverified { .. } => Severity::Warn,
                _ => Severity::Info,
            },
            Event::TimedCheck {
                route,
                purpose,
                outcome,
                duration_ms: duration.map(millis),
            },
        );
    }

    pub(super) fn related_operation(&self, other: &Self) -> Option<OperationId> {
        self.sink
            .as_ref()
            .zip(other.sink.as_ref())
            .filter(|(sink, source)| self.id() != other.id() && sink.same_session(source))
            .map(|_| other.id())
    }
}
