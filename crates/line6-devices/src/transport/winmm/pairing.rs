use super::Refusal;
use std::collections::BTreeSet;

pub(super) const HARDWARE_ID: &str = r"USB\VID_0E41&PID_4650";
pub(super) const MAX_PATH_BYTES: u32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterfacePath(Vec<u16>);

impl InterfacePath {
    /// Accept the exact UTF-16 buffer returned by the two WinMM size queries
    /// and the intervening path query. Do not interpret the path as an ID.
    pub fn from_query(before: u32, after: u32, units: Vec<u16>) -> Option<Self> {
        if before != after
            || !(4..=MAX_PATH_BYTES).contains(&before)
            || !before.is_multiple_of(2)
            || units.len() != (before / 2) as usize
            || units.last() != Some(&0)
            || units[..units.len() - 1]
                .iter()
                .any(|&unit| unit == 0 || unit == u16::MAX)
            || String::from_utf16(&units[..units.len() - 1]).is_err()
        {
            return None;
        }
        Some(Self(units))
    }

    pub fn as_terminated_utf16(&self) -> &[u16] {
        &self.0
    }
}

/// The result of following the interface-owning devnode's ancestry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ancestor {
    Podxt(String),
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub path: InterfacePath,
    pub ancestor: Ancestor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub id: u32,
    /// None means the path query or PnP ancestry could not be established.
    pub binding: Option<Binding>,
}

/// Metadata for a present whole PODxt Live devnode from independent inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub instance_id: String,
    pub started: bool,
    pub has_problem: bool,
    pub service: Option<String>,
    pub driver_version: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    pub units: Vec<Unit>,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub instance_id: String,
    pub input_id: u32,
    pub output_id: u32,
}

impl Inventory {
    pub fn select(&self) -> Result<Pair, Refusal> {
        let [unit] = self.units.as_slice() else {
            return Err(Refusal::UnitCount(self.units.len()));
        };
        if !is_whole_instance(&unit.instance_id) {
            return Err(Refusal::InvalidInstanceId);
        }
        if !unit.started || unit.has_problem {
            return Err(Refusal::UnitNotReady);
        }
        if !unit
            .service
            .as_deref()
            .is_some_and(|service| service.eq_ignore_ascii_case("L6PODLV"))
            || unit.driver_version.as_deref() != Some("4.2.7.7")
        {
            return Err(Refusal::UnsupportedDriver);
        }
        Ok(Pair {
            input_id: select_port(Direction::Input, &self.inputs, &unit.instance_id)?,
            output_id: select_port(Direction::Output, &self.outputs, &unit.instance_id)?,
            instance_id: unit.instance_id.clone(),
        })
    }
}

pub(super) fn is_whole_instance(id: &str) -> bool {
    id.rsplit_once('\\').is_some_and(|(hardware, suffix)| {
        hardware.eq_ignore_ascii_case(HARDWARE_ID) && !suffix.is_empty() && !suffix.contains('\0')
    })
}

fn select_port(direction: Direction, ports: &[Port], instance_id: &str) -> Result<u32, Refusal> {
    let mut seen = BTreeSet::new();
    let mut matched = Vec::new();
    for port in ports {
        // MIDI_MAPPER is UINT(-1). The source enumerates the real IDs only.
        if port.id == u32::MAX || !seen.insert(port.id) {
            return Err(Refusal::InvalidPortId(direction, port.id));
        }
        match port.binding.as_ref().map(|binding| &binding.ancestor) {
            Some(Ancestor::Other) => {}
            Some(Ancestor::Podxt(id)) if id.eq_ignore_ascii_case(instance_id) => {
                matched.push(port.id);
            }
            // An unresolved port could hide a second direction. A conflicting
            // ancestor also makes the independently collected inventory suspect.
            _ => return Err(Refusal::UnresolvedPort(direction, port.id)),
        }
    }
    match matched.as_slice() {
        [id] => Ok(*id),
        _ => Err(Refusal::PortCount(direction, matched.len())),
    }
}
