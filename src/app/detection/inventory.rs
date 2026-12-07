//! Passive USB observations. Only the UI thread reconciles attachment state.
use super::{
    DetectedDevice, DetectionService, DeviceDiscovery, DiscoveryProfile, MetadataError,
    PresenceSource, Scan, UsbDevice,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;
use variax_workbench::session_log::{
    ConnectionOutcome, ConnectionReason, ConnectionRoute, ConnectionStage, Endpoint, Operation,
    SessionLog,
};

pub(super) struct Observation {
    pub usb: UsbDevice,
    pub automatic: bool,
    pub address: Option<u8>,
    pub registry_id: Option<u64>,
    pub open_candidate: bool,
    pub readiness_reason: Option<String>,
    pub observed_coordinates: (Option<String>, Option<u8>),
}

pub(super) type Snapshot = Result<BTreeMap<String, Observation>, MetadataError>;

pub(super) fn capture(source: &dyn PresenceSource, profiles: &[DiscoveryProfile]) -> Snapshot {
    let mut listed = BTreeMap::new();
    for usb in source.usb_devices()? {
        let path = usb.sysfs_name.clone();
        if listed.contains_key(&path) {
            return Err(MetadataError::Unreadable(
                "the USB device list (duplicate attachment path)".into(),
            ));
        }
        let id = DetectionService::usb_id(&usb);
        let automatic = profiles.iter().any(|profile| {
            matches!(profile.discovery, DeviceDiscovery::Automatic(candidate) if candidate == id)
        });
        let address = if automatic {
            source.usb_address(&path)
        } else {
            None
        };
        let registry_id = source.usb_registry_id(&path);
        let open_candidate = source.usb_open_candidate(&path);
        let readiness_reason = source.usb_readiness_reason(&path).or_else(|| {
            (!open_candidate).then(|| "Guitar: PODxt Live USB interfaces unavailable".into())
        });
        let observed_coordinates = if registry_id.is_some() {
            source.observed_usb_coordinates(&path)
        } else {
            (None, None)
        };
        listed.insert(
            path,
            Observation {
                usb,
                automatic,
                address,
                registry_id,
                open_candidate,
                readiness_reason,
                observed_coordinates,
            },
        );
    }
    Ok(listed)
}

pub(super) enum Source {
    // The native adapter can retain a previous observation between samples.
    // Only the worker ever locks it.
    #[cfg_attr(
        not(any(
            target_os = "linux",
            target_os = "windows",
            test,
            all(target_os = "macos", feature = "usb")
        )),
        allow(dead_code)
    )]
    Background(Arc<Mutex<Box<dyn PresenceSource + Send>>>),
    #[cfg(test)]
    InlineFixture(Box<dyn PresenceSource>),
}

impl Source {
    #[cfg(any(
        target_os = "linux",
        target_os = "windows",
        test,
        all(target_os = "macos", feature = "usb")
    ))]
    pub(super) fn background(source: Box<dyn PresenceSource + Send>) -> Self {
        Self::Background(Arc::new(Mutex::new(source)))
    }

    #[cfg(test)]
    pub(super) fn inline_fixture(&self) -> Option<&dyn PresenceSource> {
        match self {
            Self::InlineFixture(source) => Some(&**source),
            Self::Background(_) => None,
        }
    }

    fn start(
        &self,
        profiles: &'static [DiscoveryProfile],
    ) -> Result<JoinHandle<Snapshot>, MetadataError> {
        let source = match self {
            Self::Background(source) => Arc::clone(source),
            #[cfg(test)]
            Self::InlineFixture(_) => unreachable!("inline fixtures refresh synchronously"),
        };
        std::thread::Builder::new()
            .name("usb-inventory".into())
            .spawn(move || {
                let source = source.lock().unwrap_or_else(PoisonError::into_inner);
                capture(&**source, profiles)
            })
            .map_err(|error| {
                MetadataError::Unreadable(format!("the USB inventory worker ({error})"))
            })
    }
}

#[derive(Clone)]
struct Request {
    serial: u64,
    scan: Scan,
    trace: Operation,
}

struct Running {
    request: Request,
    worker: JoinHandle<Snapshot>,
}

#[derive(Default)]
pub(in crate::editor) struct InventoryRefresh {
    serial: u64,
    pending: Option<Request>,
    running: Option<Running>,
    startup: Option<Operation>,
}

impl InventoryRefresh {
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.running.is_some()
    }

    pub fn startup(&mut self, log: Option<&SessionLog>) -> &Operation {
        self.startup.get_or_insert_with(|| {
            let operation = log.map_or_else(
                || Operation::begin(Endpoint::Workbench),
                |log| Operation::with_log(log, Endpoint::Workbench),
            );
            operation.connection(
                ConnectionRoute::Unspecified,
                ConnectionStage::Startup,
                ConnectionOutcome::Started,
            );
            operation
        })
    }

    pub fn request(&mut self, scan: Scan) {
        // Coalesce explicit requests without losing consent for a manual scan.
        let scan = match self.current_request() {
            Some(Request {
                scan: Scan::Confirmed,
                ..
            }) => Scan::Confirmed,
            _ => scan,
        };
        let trace = self.startup(None).child(Endpoint::Workbench);
        if matches!(scan, Scan::Confirmed) {
            trace.connection_reason(
                ConnectionRoute::Unspecified,
                ConnectionStage::Scan,
                ConnectionOutcome::Started,
                ConnectionReason::ConfirmedScan,
            );
        } else {
            trace.connection(
                ConnectionRoute::Unspecified,
                ConnectionStage::Scan,
                ConnectionOutcome::Started,
            );
        }
        self.serial += 1;
        if let Some(previous) = self.pending.replace(Request {
            serial: self.serial,
            scan,
            trace,
        }) {
            previous.record(ConnectionOutcome::Stale);
        }
    }

    pub fn invalidate(&mut self) {
        // A device event received during a scan may be newer than its snapshot.
        // Take a fresh observation without widening a manual scan's consent.
        if let Some(request) = self.current_request() {
            self.request(request.scan);
        }
    }

    fn current_request(&self) -> Option<Request> {
        self.pending
            .as_ref()
            .or_else(|| self.running.as_ref().map(|running| &running.request))
            .filter(|request| request.serial == self.serial)
            .cloned()
    }

    pub fn discard(&mut self) {
        self.serial += 1;
        if let Some(request) = self.pending.take() {
            request.record(ConnectionOutcome::Cancelled);
        }
    }

    pub fn poll(
        &mut self,
        service: &mut DetectionService,
        profiles: &'static [DiscoveryProfile],
    ) -> Option<(Scan, Result<Vec<DetectedDevice>, MetadataError>)> {
        if let Some(startup) = &self.startup {
            service.set_trace_root(startup);
        }
        if let Some(running) = &self.running {
            if !running.worker.is_finished() {
                return None;
            }
            let Running { request, worker } = self.running.take().expect("finished inventory");
            let snapshot = worker.join().unwrap_or_else(|_| {
                Err(MetadataError::Unreadable(
                    "the USB inventory worker failed".into(),
                ))
            });
            if request.serial == self.serial {
                let result = service.apply_inventory(
                    request.scan,
                    profiles,
                    Instant::now(),
                    snapshot,
                    Some(&request.trace),
                );
                request.record_result(&result);
                return Some((request.scan, result));
            }
            request.record(ConnectionOutcome::Stale);
        }
        let request = self.pending.take()?;
        #[cfg(test)]
        if let Some(source) = service.source.inline_fixture() {
            let snapshot = capture(source, profiles);
            let result = service.apply_inventory(
                request.scan,
                profiles,
                Instant::now(),
                snapshot,
                Some(&request.trace),
            );
            request.record_result(&result);
            return Some((request.scan, result));
        }
        match service.source.start(profiles) {
            Ok(worker) => self.running = Some(Running { request, worker }),
            Err(error) => {
                let result = service.apply_inventory(
                    request.scan,
                    profiles,
                    Instant::now(),
                    Err(error),
                    Some(&request.trace),
                );
                request.record_result(&result);
                return Some((request.scan, result));
            }
        }
        None
    }
}

impl Request {
    fn record(&self, outcome: ConnectionOutcome) {
        self.trace
            .connection(ConnectionRoute::Unspecified, ConnectionStage::Scan, outcome);
    }

    fn record_result(&self, result: &Result<Vec<DetectedDevice>, MetadataError>) {
        self.record(match result {
            Ok(devices) if devices.is_empty() => ConnectionOutcome::NoDevice,
            Ok(_) => ConnectionOutcome::Observed,
            Err(_) => ConnectionOutcome::Failed,
        });
    }
}
