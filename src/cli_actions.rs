//! Command admission, help and coverage for the Workbench CLI. Coverage is
//! descriptive and cannot unlock a gate or admit any device operation.

mod commands;
mod devices;
mod inventory;

pub use commands::{Command, CommandSpec, LegacyCommand, Section, WorkbenchCommand};
pub use devices::{Unit, UnitSelectionError, device_help, family_id, resolve_unit};

use std::fmt::Write as _;

use crate::rig::{Operation, ProductProfile};

#[derive(Clone, Copy)]
enum Split {
    OfflineFile,
    PodxtSession,
    DeviceReads,
    LiveEdits,
    Recall,
    CatalogueOnly,
}

impl Split {
    const fn anchor(self) -> &'static str {
        match self {
            Self::OfflineFile => "offline-files-and-libraries",
            Self::PodxtSession => "podxt-offline-session-adoption",
            Self::DeviceReads => "device-reads",
            Self::LiveEdits => "live-edits",
            Self::Recall => "recall",
            Self::CatalogueOnly => "catalogue-only-capabilities",
        }
    }

    const fn pending(self) -> Coverage {
        // Keep using the parent when a split has no assigned issue.
        Coverage::Pending {
            issue: match self {
                Self::CatalogueOnly => 372,
                _ => 316,
            },
            split: self,
        }
    }
}

#[derive(Clone, Copy)]
enum Coverage {
    Implemented(Command),
    CatalogueOnly(&'static str),
    Exempt { issue: u16, reason: &'static str },
    Pending { issue: u16, split: Split },
}

impl Coverage {
    fn plain(self) -> String {
        match self {
            Self::Implemented(command) => format!("implemented: {}", command.spec().path.join(" ")),
            Self::CatalogueOnly(reason) => format!("catalogue only: {reason}"),
            Self::Exempt { issue, reason } => format!("exempt: #{issue} ({reason})"),
            Self::Pending { issue, split } => format!("pending: #{issue} ({})", split.anchor()),
        }
    }

    fn markdown(self) -> String {
        match self {
            Self::Implemented(command) => {
                format!("Implemented · `{}`", command.spec().path.join(" "))
            }
            Self::CatalogueOnly(reason) => format!("Catalogue only · {reason}"),
            Self::Exempt { issue, reason } => format!(
                "Exempt · [#{issue}](https://github.com/guirossibrum/VariaxWorkbench/issues/{issue}) · {reason}"
            ),
            Self::Pending { issue, split } => format!(
                "Pending · [#{issue}](https://github.com/guirossibrum/VariaxWorkbench/issues/{issue}) · [{}](./cli-coverage.md#{})",
                split.anchor().replace('-', " "),
                split.anchor(),
            ),
        }
    }
}

const OFFLINE_REST_PENDING: Coverage = Coverage::Pending {
    issue: 369,
    split: Split::OfflineFile,
};

const fn workbench(command: WorkbenchCommand) -> Coverage {
    Coverage::Implemented(Command::Workbench(command))
}

/// Render the coverage inventory using the same command specifications as help.
pub fn inventory_markdown() -> String {
    let rows = inventory_rows();
    let (mut implemented, mut pending, mut exempt, mut catalogue_only) = (0, 0, 0, 0);
    for (_, coverage) in &rows {
        match coverage {
            Coverage::Implemented(_) => implemented += 1,
            Coverage::Pending { .. } => pending += 1,
            Coverage::Exempt { .. } => exempt += 1,
            Coverage::CatalogueOnly(_) => catalogue_only += 1,
        }
    }

    let mut output = String::from(concat!(
        "# Workbench CLI action inventory\n\n",
        "See the [tracking splits](./cli-coverage.md). ",
        "Pending indicates tracked work or a catalogue capability awaiting product scope.\n\n",
    ));
    writeln!(
        output,
        "{} rows · {implemented} implemented · {pending} pending · {exempt} exempt · {catalogue_only} catalogue only\n",
        rows.len(),
    )
    .unwrap();
    output.push_str(concat!(
        "| GUI action or capability | CLI coverage |\n",
        "| --- | --- |\n",
    ));
    for (name, coverage) in rows {
        writeln!(output, "| {name} | {} |", coverage.markdown()).unwrap();
    }
    output
}

fn inventory_rows() -> Vec<(String, Coverage)> {
    use line6_devices::family::podxt::{Control, LiveControl, Setting};

    let mut rows = Vec::new();
    for group in inventory::GROUPS {
        rows.extend(
            group
                .iter()
                .map(|(name, coverage)| (format!("`{name}`"), *coverage)),
        );
    }
    for control in Control::ALL
        .into_iter()
        .map(LiveControl::Basic)
        .chain(Setting::ALL.into_iter().map(LiveControl::Additional))
    {
        rows.push((
            format!("PODxt control/{} (offline file)", control.name()),
            if crate::pod_preset::pod_parameter_table()
                .parameters
                .iter()
                .any(|parameter| parameter.file_live_control() == Some(control))
            {
                workbench(WorkbenchCommand::PodxtEdit)
            } else {
                OFFLINE_REST_PENDING
            },
        ));
        rows.push((
            format!("PODxt control/{} (staged or live)", control.name()),
            workbench(WorkbenchCommand::DevicePodxtEdit),
        ));
    }
    for step in crate::rig_check::catalogue::STEPS {
        rows.push((
            format!("Rig Check {} {} (Practice)", step.id, step.title),
            workbench(WorkbenchCommand::RigCheckPractice),
        ));
        rows.push((
            format!("Rig Check {} {} (Real)", step.id, step.title),
            workbench(WorkbenchCommand::RigCheckRun),
        ));
    }
    for profile in ProductProfile::ALL {
        let id = family_id(profile.family());
        let label = profile.label();
        rows.push((
            format!("Family `{id}` · {label}"),
            devices::profile_coverage(profile),
        ));
        for operation in Operation::ALL {
            rows.push((
                format!("`{id}/{operation:?}` · {label}"),
                devices::capability_coverage(profile, operation),
            ));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::ffi::OsString;

    #[test]
    fn registry_paths_are_unique_and_resolve_to_the_advertised_command() {
        let mut paths = BTreeSet::new();
        for command in Command::all() {
            let path = command.spec().path;
            assert!(paths.insert(path), "duplicate CLI path {path:?}");
            let args: Vec<_> = path.iter().map(OsString::from).collect();
            assert_eq!(Command::resolve(&args), Some(command));
        }
    }

    #[test]
    fn inflight_podxt_undo_tracks_linux_coverage_and_macos_exemptions() {
        let rows = inventory_rows();
        for action in ["UndoStageEdit", "CancelLiveUndo"] {
            assert!(rows.iter().any(|(row, coverage)| row
                == &format!("`PodxtAction::{action} · Linux while a direct edit is in flight`")
                && matches!(coverage, Coverage::Implemented(_))));
            assert!(rows.iter().any(|(row, coverage)| row == &format!("`PodxtAction::{action} · macOS while a direct edit is in flight`")
                && matches!(coverage, Coverage::Exempt { issue: 595, reason } if reason.contains("macOS"))));
        }
    }

    #[test]
    fn action_and_capability_inventory_rows_have_documented_coverage() {
        fn validate(coverage: Coverage) {
            match coverage {
                Coverage::Implemented(command) => {
                    assert!(Command::all().any(|item| item == command))
                }
                Coverage::CatalogueOnly(reason) => assert!(!reason.is_empty()),
                Coverage::Exempt { issue, reason } => {
                    assert!(!reason.is_empty(), "missing reason for #{issue}");
                    // The remaining macOS slice (#595) inherits the owner's
                    // temporary Undo exemption recorded on #556.
                    let decision_issue = if issue == 595 { 556 } else { issue };
                    assert!(
                        include_str!("../docs/cli-coverage.md")
                            .contains(&format!("/issues/{decision_issue}#issuecomment-")),
                        "missing owner decision for #{issue}"
                    );
                }
                Coverage::Pending { issue, split } => {
                    assert_ne!(issue, 0, "missing issue for {}", split.anchor());
                    let guide = include_str!("../docs/cli-coverage.md");
                    assert!(
                        guide.lines().any(|line| line
                            .strip_prefix("### ")
                            .is_some_and(|title| title.to_ascii_lowercase().replace(' ', "-")
                                == split.anchor())),
                        "missing tracking split {}",
                        split.anchor()
                    );
                }
            }
        }

        let mut actions = BTreeSet::new();
        for (name, coverage) in inventory_rows() {
            assert!(actions.insert(name.clone()), "duplicate mapping for {name}");
            validate(coverage);
        }
        for profile in ProductProfile::ALL {
            assert!(device_help(Some(family_id(profile.family()))).is_some());
        }
    }

    #[test]
    fn select_eligible_logical_unit_in_family() {
        use crate::rig::DeviceFamily::{PodXt, VariaxWorkbench};
        use ProductProfile::{PodxtLive, Variax600};
        use UnitSelectionError::{DuplicateUnitId, NoMatch, UnitIdRequired};

        let units = [
            Unit {
                id: "host-1/pod",
                profile: PodxtLive,
            },
            Unit {
                id: "host-1/variax",
                profile: Variax600,
            },
            Unit {
                id: "host-2/pod",
                profile: PodxtLive,
            },
            Unit {
                id: "host-2/pod",
                profile: PodxtLive,
            },
        ];
        assert_eq!(resolve_unit(&units[..2], PodXt, None), Ok(&units[0]));
        assert_eq!(resolve_unit(&units, VariaxWorkbench, None), Ok(&units[1]));
        assert_eq!(resolve_unit(&units[..3], PodXt, None), Err(UnitIdRequired));
        assert_eq!(
            resolve_unit(&units[..3], PodXt, Some("host-2/pod")),
            Ok(&units[2])
        );
        assert_eq!(
            resolve_unit(&units, PodXt, Some("host-2/pod")),
            Err(DuplicateUnitId)
        );
        assert_eq!(
            resolve_unit(&units, PodXt, Some("host-1/variax")),
            Err(NoMatch)
        );
        assert_eq!(resolve_unit(&[], PodXt, None), Err(NoMatch));
    }
}
