use super::{
    EditorDefaults, EditorServices, FamilyInfo, FamilyTab, ProductFamily, TabSource, egui,
};
use variax_workbench::{
    HistoryAction,
    workbench_hd_preview::{FILE_BYTES_CEILING, FileKind},
};

mod layout;
#[cfg(test)]
pub(super) mod tests;

pub(super) struct Family;

pub(super) const FAMILY: Family = Family;

impl ProductFamily for Family {
    fn info(&self) -> FamilyInfo {
        FamilyInfo {
            id: "workbench-hd",
            title: "Workbench HD",
            new_label: "Workbench HD",
            ceiling: FILE_BYTES_CEILING,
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
pub(super) struct WorkbenchHdTab {
    names: Vec<String>,
}

impl WorkbenchHdTab {
    pub(super) fn preview_factory(&mut self, names: &[String]) {
        self.names = names.to_vec();
    }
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
