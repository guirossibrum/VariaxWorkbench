use std::{path::Path, process::Command as ProcessCommand};

use crate::session_log::{HelpLink, PodxtFileControl};

impl HelpLink {
    pub const ALL: [Self; 11] = [
        Self::G1Procedure,
        Self::G1Test,
        Self::PhaseTwoReview,
        Self::PhaseThreeReview,
        Self::CompletePresets,
        Self::CustomTunings,
        Self::OfflineResults,
        Self::CalculationReference,
        Self::ProjectBoard,
        Self::Issues,
        Self::PullRequests,
    ];

    pub fn details(self) -> (&'static str, &'static str) {
        match self {
            Self::G1Procedure => (
                "G1 procedure and authorization record (#131)",
                "https://github.com/guirossibrum/VariaxWorkbench/issues/131",
            ),
            Self::G1Test => (
                "Your G1 test (#125)",
                "https://github.com/guirossibrum/VariaxWorkbench/issues/125",
            ),
            Self::PhaseTwoReview => (
                "Phase 2 exit review (#149)",
                "https://github.com/guirossibrum/VariaxWorkbench/issues/149",
            ),
            Self::PhaseThreeReview => (
                "Phase 3 exit review (#150)",
                "https://github.com/guirossibrum/VariaxWorkbench/issues/150",
            ),
            Self::CompletePresets => (
                "Compare complete presets with original Workbench (#6)",
                "https://github.com/guirossibrum/VariaxWorkbench/issues/6",
            ),
            Self::CustomTunings => (
                "Expand tests for custom tunings, bends and sustain (#33)",
                "https://github.com/guirossibrum/VariaxWorkbench/issues/33",
            ),
            Self::OfflineResults => (
                "Review the offline results and remaining gaps (#22)",
                "https://github.com/guirossibrum/VariaxWorkbench/issues/22",
            ),
            Self::CalculationReference => (
                "Check the original Workbench calculation reference (#5)",
                "https://github.com/guirossibrum/VariaxWorkbench/issues/5",
            ),
            Self::ProjectBoard => (
                "Project board",
                "https://github.com/users/guirossibrum/projects/17",
            ),
            Self::Issues => (
                "All issues",
                "https://github.com/guirossibrum/VariaxWorkbench/issues",
            ),
            Self::PullRequests => (
                "Pull requests",
                "https://github.com/guirossibrum/VariaxWorkbench/pulls",
            ),
        }
    }
}

#[derive(Clone, serde::Serialize)]
pub struct SourceCheckout {
    pub commit: String,
    pub branch: String,
    pub origin: Option<String>,
    pub changed_files: usize,
}

impl SourceCheckout {
    pub fn read(checkout: &Path) -> Option<Self> {
        if !checkout.join(".git").exists() {
            return None;
        }
        let git = || {
            let mut command = ProcessCommand::new("git");
            command
                .env("GIT_NO_LAZY_FETCH", "1")
                .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
                .arg(checkout);
            command
        };
        let output = git()
            .args([
                "status",
                "--porcelain=v2",
                "--branch",
                "--no-ahead-behind",
                "--untracked-files=all",
            ])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let mut status = Self::parse_status(&String::from_utf8_lossy(&output.stdout))?;
        status.origin = git()
            .args(["config", "--local", "--get", "remote.origin.url"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| readable_origin(String::from_utf8_lossy(&output.stdout).trim()))
            .filter(|origin| !origin.is_empty());
        Some(status)
    }

    pub fn parse_status(status: &str) -> Option<Self> {
        let commit = status
            .lines()
            .find_map(|line| line.strip_prefix("# branch.oid "))?
            .to_owned();
        let branch = status
            .lines()
            .find_map(|line| line.strip_prefix("# branch.head "))?
            .to_owned();
        // Porcelain v2 quotes filenames containing line breaks and emits one row per change.
        let changed_files = status.lines().filter(|line| !line.starts_with('#')).count();
        Some(Self {
            commit,
            branch,
            origin: None,
            changed_files,
        })
    }
}

pub fn readable_origin(origin: &str) -> String {
    if let Some((scheme, rest)) = origin.split_once("://") {
        // Remote URLs can contain credentials in the user info, query, or fragment.
        let rest = rest.split(['?', '#']).next().unwrap_or(rest);
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let host = authority.rsplit('@').next().unwrap_or(authority);
        return format!("{scheme}://{host}{path}");
    }
    origin.to_owned()
}

pub const PODXT_MODEL_PACKS: [(u8, &str, PodxtFileControl); 4] = [
    (1, "Metal Shop", PodxtFileControl::MetalShop),
    (2, "Collector Classics", PodxtFileControl::CollectorClassics),
    (4, "FX Junkie", PodxtFileControl::FxJunkie),
    (8, "Bass Expansion", PodxtFileControl::BassExpansion),
];

/// The passive USB details shown for a macOS PODxt Live and its Variax relay.
pub fn podxt_usb_details(
    path: Option<&str>,
    address: Option<u8>,
    open_candidate: bool,
    readiness_reason: Option<&str>,
    firmware: Option<&str>,
) -> String {
    let path = path.unwrap_or("unknown");
    let address = address.map_or_else(|| "unknown".into(), |value| value.to_string());
    let readiness = if open_candidate {
        "macOS published USB interfaces 0 and 1."
    } else {
        readiness_reason.unwrap_or("USB readiness unknown.")
    };
    let pod = match firmware {
        Some(version) if open_candidate => format!("PODxt Live firmware {version} verified."),
        Some(version) => format!("Last verified PODxt Live firmware {version}."),
        None => "PODxt Live firmware unverified.".into(),
    };
    format!(
        "PODxt Live direct USB, path {path}, address {address}. {readiness} {pod} Variax identity uses the PODxt Live relay on interface 1. USB configuration unknown."
    )
}

#[cfg(test)]
mod usb_details_tests {
    use super::podxt_usb_details;

    #[test]
    fn usb_details_distinguish_passive_and_last_verified_observations() {
        assert_eq!(
            podxt_usb_details(Some("8-2.1"), Some(7), true, None, None),
            "PODxt Live direct USB, path 8-2.1, address 7. macOS published USB interfaces 0 and 1. PODxt Live firmware unverified. Variax identity uses the PODxt Live relay on interface 1. USB configuration unknown."
        );
        let blocked = podxt_usb_details(
            None,
            None,
            false,
            Some("Interface 1 is missing."),
            Some("3.01"),
        );
        assert!(blocked.contains("path unknown, address unknown. Interface 1 is missing."));
        assert!(blocked.contains("Last verified PODxt Live firmware 3.01."));
    }
}
