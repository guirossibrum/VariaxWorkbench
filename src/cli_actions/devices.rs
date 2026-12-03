use std::fmt::Write as _;

use crate::rig::{
    self, CapabilityState, Component, DeviceFamily, Operation, ProductProfile, VersionKnowledge,
};

use super::commands::WorkbenchCommand as W;
use super::{Coverage, Split, workbench};

/// Stable command selector for a declared family. A model and its firmware
/// facts still come from its product profile.
pub const fn family_id(family: DeviceFamily) -> &'static str {
    match family {
        DeviceFamily::VariaxWorkbench => "variax",
        DeviceFamily::PodXt => "podxt",
        DeviceFamily::VariaxHd => "workbench-hd",
        DeviceFamily::Jtv => "jtv",
        DeviceFamily::PodHd => "hd500x",
    }
}

pub(super) const fn profile_coverage(profile: ProductProfile) -> Coverage {
    match profile {
        ProductProfile::Variax600 | ProductProfile::PodxtLive | ProductProfile::WorkbenchHd => {
            workbench(W::PresetInspect)
        }
        ProductProfile::PodHd500x => workbench(W::HdInspect),
        ProductProfile::Jtv69 => Split::CatalogueOnly.pending(),
    }
}

pub(super) fn capability_coverage(profile: ProductProfile, op: Operation) -> Coverage {
    use Operation::*;
    use ProductProfile::{Jtv69, PodHd500x, PodxtLive, Variax600, WorkbenchHd};

    let exemption = match (profile, op) {
        (Variax600 | PodxtLive | WorkbenchHd | Jtv69 | PodHd500x, FlashFirmware | ResetDevice) => {
            Some("Device firmware installation and reset are outside product scope.")
        }
        (Variax600 | PodxtLive | WorkbenchHd | Jtv69 | PodHd500x, InstallModule) => {
            Some("The app has no defined module-install workflow.")
        }
        (Variax600 | WorkbenchHd | Jtv69, OpenPodPreset | EditPodPreset) => {
            Some("POD preset workflows belong to POD profiles.")
        }
        (
            PodxtLive | PodHd500x,
            OpenGuitarPreset | OpenGuitarBank | SaveGuitarCopy | ApplyFamilyMath,
        ) => Some("Guitar files and coefficient math belong to guitar profiles."),
        (
            Variax600 | PodxtLive | WorkbenchHd | Jtv69,
            InspectOfflineDeviceDescriptor | TransformOfflineRecord,
        ) => Some("The offline descriptor and record transform are specific to HD500X."),
        _ => None,
    };
    if let Some(reason) = exemption {
        return Coverage::Exempt { issue: 372, reason };
    }

    let pending = match op {
        OpenGuitarPreset if profile == ProductProfile::Variax600 => {
            return workbench(W::PresetInspect);
        }
        OpenGuitarPreset if profile == WorkbenchHd => return workbench(W::WorkbenchHdEdit),
        OpenPodPreset if profile == ProductProfile::PodxtLive => {
            return workbench(W::PresetInspect);
        }
        EditPodPreset if profile == ProductProfile::PodxtLive => {
            return workbench(W::PodxtEdit);
        }
        OpenPodPreset if profile == ProductProfile::PodHd500x => return workbench(W::HdInspect),
        EditPodPreset if profile == ProductProfile::PodHd500x => return workbench(W::HdEdit),
        EnumerateUsb
            if matches!(
                profile,
                ProductProfile::Variax600 | ProductProfile::PodxtLive
            ) =>
        {
            return workbench(W::DeviceList);
        }
        OpenGuitarBank if profile == ProductProfile::Variax600 => {
            return workbench(W::VariaxInspect);
        }
        SaveGuitarCopy if profile == ProductProfile::Variax600 => return workbench(W::VariaxEdit),
        ApplyFamilyMath if profile == ProductProfile::Variax600 => return workbench(W::Session),
        TransformOfflineRecord if profile == ProductProfile::PodHd500x => {
            return workbench(W::HdTransformRecord);
        }
        OpenGuitarPreset
        | OpenPodPreset
        | OpenGuitarBank
        | SaveGuitarCopy
        | EditPodPreset
        | ApplyFamilyMath
        | TransformOfflineRecord => Split::OfflineFile,
        InspectFirmware
            if matches!(
                profile,
                ProductProfile::Variax600 | ProductProfile::PodxtLive | ProductProfile::PodHd500x
            ) =>
        {
            return workbench(W::DeviceFirmware);
        }
        InspectOfflineDeviceDescriptor if profile == ProductProfile::PodHd500x => {
            return workbench(W::HdDescriptor);
        }
        SelectRecordRoute if profile == ProductProfile::PodxtLive => {
            return workbench(W::RecordingSession);
        }
        InspectFirmware | InspectOfflineDeviceDescriptor | SelectRecordRoute => {
            Split::CatalogueOnly
        }
        ReadInstalledUsbComponent if profile == ProductProfile::Variax600 => {
            return Coverage::CatalogueOnly(
                "The bridged guitar has no separate USB firmware component.",
            );
        }
        ReadInstalledUsbComponent if profile == ProductProfile::PodxtLive => {
            return Coverage::CatalogueOnly(
                "The installed USB firmware component is unknown (#20).",
            );
        }
        OpenMidi if profile == ProductProfile::PodxtLive => return workbench(W::DeviceStatus),
        OpenMidi if profile == ProductProfile::Variax600 => {
            return workbench(W::DeviceStatus);
        }
        BindDriver if profile == ProductProfile::Variax600 => return workbench(W::DeviceCheck),
        BindDriver if profile == ProductProfile::PodxtLive => {
            return Coverage::CatalogueOnly(
                "Device Check inspects the existing PODxt driver binding. The app does not install or bind that driver.",
            );
        }
        EnumerateUsb | ReadInstalledUsbComponent | OpenMidi | BindDriver => Split::DeviceReads,
        SendControl if profile == ProductProfile::Variax600 => return workbench(W::Session),
        SendControl if profile == ProductProfile::PodxtLive => {
            return workbench(W::DevicePodxtEdit);
        }
        SendControl if profile == ProductProfile::PodHd500x => Split::CatalogueOnly,
        SendControl => Split::LiveEdits,
        SwitchBank if profile == ProductProfile::PodxtLive => {
            return workbench(W::DeviceSelectPodxt);
        }
        SwitchBank if profile == ProductProfile::Variax600 => {
            return workbench(W::DeviceSelectVariax);
        }
        SwitchBank => Split::Recall,
        StartAudioCapture | StopAudioCapture | OpenAudioStream | FlashFirmware | ResetDevice
        | InstallModule => Split::CatalogueOnly,
    };
    match rig::declared_capability(profile, op).state {
        CapabilityState::Unsupported | CapabilityState::Unverified => {
            Split::CatalogueOnly.pending()
        }
        _ if matches!(profile, ProductProfile::WorkbenchHd | ProductProfile::Jtv69) => {
            Split::CatalogueOnly.pending()
        }
        _ => pending.pending(),
    }
}

pub fn device_help(family: Option<&str>) -> Option<String> {
    let mut profiles = ProductProfile::ALL
        .into_iter()
        .filter(|profile| family.is_none_or(|id| id == family_id(profile.family())))
        .peekable();
    profiles.peek()?;
    let mut output = String::from(
        "Offline declarations. Installed firmware and connected capabilities require verification.\n",
    );
    for profile in profiles {
        let id = family_id(profile.family());
        let name = profile.label();
        writeln!(output, "\n{id}  {name}").unwrap();
        match rig::declared_version(profile, Component::ArchivedContainer) {
            VersionKnowledge::ArchivedDeclaration { word, label, .. } => {
                writeln!(output, "  Archived firmware {label} (0x{word:08x})").unwrap();
            }
            VersionKnowledge::Unknown { evidence }
            | VersionKnowledge::NotEstablished { evidence }
            | VersionKnowledge::NotApplicable { evidence } => {
                writeln!(output, "  Firmware catalogue: {evidence}").unwrap();
            }
        }
        for op in Operation::ALL {
            let state = match rig::declared_capability(profile, op).state {
                CapabilityState::Offline => "offline",
                CapabilityState::Planned { .. } => "planned",
                CapabilityState::Locked => "no live route in static matrix",
                CapabilityState::Unverified => "unverified",
                CapabilityState::Unsupported => "unsupported",
            };
            writeln!(
                output,
                "  {op:?}  [{state}]  {}",
                capability_coverage(profile, op).plain()
            )
            .unwrap();
        }
    }
    Some(output)
}

/// An already verified and eligible logical unit supplied by an operation's
/// existing discovery/admission path. IDs identify logical units, including
/// the Variax behind a PODxt bridge, and are opaque to this resolver.
#[derive(Debug, PartialEq, Eq)]
pub struct Unit<'a> {
    pub id: &'a str,
    pub profile: ProductProfile,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UnitSelectionError {
    NoMatch,
    UnitIdRequired,
    DuplicateUnitId,
}

/// Select within one family and among the supplied eligible units only.
/// This function does not discover devices or grant admission to an operation.
pub fn resolve_unit<'a, 'id>(
    units: &'a [Unit<'id>],
    family: DeviceFamily,
    id: Option<&str>,
) -> Result<&'a Unit<'id>, UnitSelectionError> {
    let mut matches = units
        .iter()
        .filter(|unit| unit.profile.family() == family && id.is_none_or(|id| unit.id == id));
    let unit = matches.next().ok_or(UnitSelectionError::NoMatch)?;
    if matches.next().is_some() {
        return Err(if id.is_some() {
            UnitSelectionError::DuplicateUnitId
        } else {
            UnitSelectionError::UnitIdRequired
        });
    }
    Ok(unit)
}
