use super::{
    EditorDefaults, EditorServices, FamilyInfo, FamilyTab, ProductFamily, TabSource, egui,
};
use variax_workbench::{
    HistoryAction,
    workbench_hd_bank_bundle::{Wb2Bank, Wb2Bundle},
    workbench_hd_preset::Wb2Preset,
};

mod layout;
#[cfg(test)]
pub(super) mod tests;

pub(super) struct Family;

pub(super) const FAMILY: Family = Family;

#[derive(Clone, Copy)]
enum FileKind {
    Preset,
    Bank,
    Bundle,
}

impl FileKind {
    fn identify(bytes: &[u8]) -> Option<Self> {
        match (bytes.get(..4), bytes.get(8..12)) {
            (Some(b"FORM"), Some(b"WB2P")) => Some(Self::Preset),
            (Some(b"FORM"), Some(b"WB2K")) => Some(Self::Bank),
            (Some(b"FORM"), Some(b"WB2B")) => Some(Self::Bundle),
            _ => None,
        }
    }

    fn read_names(self, bytes: &[u8]) -> Result<Vec<String>, String> {
        fn preset_name(preset: &Wb2Preset<'_>) -> String {
            match preset.name {
                Some(name) if !name.is_empty() => String::from_utf8_lossy(name).into_owned(),
                _ => "Unnamed preset".into(),
            }
        }

        Ok(match self {
            Self::Preset => vec![preset_name(&Wb2Preset::parse(bytes)?)],
            Self::Bank => Wb2Bank::parse(bytes)?
                .presets()
                .iter()
                .map(|record| preset_name(record.preset()))
                .collect(),
            Self::Bundle => Wb2Bundle::parse(bytes)?
                .banks()
                .iter()
                .flat_map(|bank| bank.presets())
                .map(|record| preset_name(record.preset()))
                .collect(),
        })
    }
}

impl ProductFamily for Family {
    fn info(&self) -> FamilyInfo {
        FamilyInfo {
            id: "workbench-hd",
            title: "Workbench HD",
            new_label: "Workbench HD",
            ceiling: variax_workbench::document::FILE_BYTES_CEILING,
            extensions: &["whd", "bnk", "bun"],
        }
    }

    fn claims(&self, bytes: &[u8]) -> bool {
        FileKind::identify(bytes).is_some()
    }

    fn open(
        &self,
        _defaults: &EditorDefaults,
        source: TabSource,
    ) -> Result<Box<dyn FamilyTab>, String> {
        let names = match source {
            TabSource::New => Vec::new(),
            TabSource::File(_, bytes) => FileKind::identify(&bytes)
                .ok_or("Expected a Workbench HD preset, bank, or bundle.")?
                .read_names(&bytes)?,
        };
        Ok(Box::new(WorkbenchHdTab { names }))
    }
}

/// The layout can show file names using the existing readers. Model data,
/// editable state and device operations are supplied by later issues.
struct WorkbenchHdTab {
    names: Vec<String>,
}

impl FamilyTab for WorkbenchHdTab {
    fn show(&mut self, ui: &mut egui::Ui, _services: &mut EditorServices<'_>) {
        layout::show(ui, &self.names);
    }

    fn pending_changes(&self) -> Vec<String> {
        Vec::new()
    }

    fn close_prompt(&mut self, _ui: &mut egui::Ui, _services: &mut EditorServices<'_>) {}

    fn status(&self) -> (&str, Option<&str>) {
        let status = if self.names.is_empty() {
            "Open a Workbench HD preset, bank, or bundle"
        } else {
            "Read-only Workbench HD file preview"
        };
        (status, None)
    }

    fn can_save(&self) -> bool {
        false
    }

    fn save_copy(&mut self, _ctx: &egui::Context, _services: &mut EditorServices<'_>) {}

    fn history_available(&self, _action: HistoryAction) -> bool {
        false
    }
}
