use super::{
    EditorDefaults, EditorServices, FamilyInfo, FamilyTab, PickRequest, ProductFamily, TabSource,
    egui,
    shell::{ShellInvocation, toolbar_command},
};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use variax_workbench::{
    HistoryAction,
    session_log::{Disposition, ShellAction},
    workbench_hd_file::{BackupLabel, Document, dated_bundle_name},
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
        let file = match source {
            TabSource::New => None,
            TabSource::File(path, bytes) => Some(Document::parse(path, bytes, None)?),
        };
        Ok(Box::new(WorkbenchHdTab {
            file,
            error: None,
            saved: false,
        }))
    }
}

pub(super) struct WorkbenchHdTab {
    file: Option<Document>,
    error: Option<String>,
    saved: bool,
}

impl WorkbenchHdTab {
    pub(super) fn file_kind(&self) -> Option<FileKind> {
        self.file.as_ref().map(Document::kind)
    }

    fn finish_save_as(&mut self, destination: PathBuf) -> Disposition {
        let result = self
            .file
            .as_mut()
            .expect("the open file")
            .save_as(destination);
        self.saved = result.is_ok();
        self.error = result.err();
        if self.saved {
            Disposition::Applied
        } else {
            Disposition::Failed
        }
    }

    pub(super) fn request_save_as(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
        invocation: Option<ShellInvocation>,
    ) {
        let closing = services.close_discards.is_some();
        let Some(file) = &self.file else {
            if let Some(invocation) = invocation {
                invocation.record(Disposition::Blocked);
            }
            if closing {
                services.close_save(Disposition::Blocked);
            }
            return;
        };
        let kind = file.kind();
        let name = if kind == FileKind::Bundle {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            dated_bundle_name(BackupLabel::User, now.as_secs())
        } else {
            file.source()
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(kind.label())
                .to_owned()
        };
        let request = PickRequest::SaveWorkbenchFile {
            name,
            extension: kind.extension().into(),
        };
        let completion = invocation.clone();
        let discarded = invocation.clone();
        let started = services.request_picker_with_discard(
            ctx,
            request,
            move |editor: &mut Self, path, services| {
                let outcome = path.map_or(Disposition::Cancelled, |path| {
                    let path = if path.extension().is_none() {
                        path.with_extension(kind.extension())
                    } else {
                        path
                    };
                    editor.finish_save_as(path)
                });
                if let Some(invocation) = completion {
                    invocation.record_file_result(outcome);
                }
                if closing {
                    services.close_save(outcome);
                    services.finish_close_if(outcome == Disposition::Applied && !editor.dirty());
                }
            },
            move || {
                if let Some(invocation) = discarded {
                    invocation.record_file_result(Disposition::Cancelled);
                }
            },
        );
        let admission = if started {
            Disposition::Queued
        } else {
            Disposition::Blocked
        };
        if let Some(invocation) = invocation {
            invocation.record(admission);
        }
        if closing {
            services.close_save(admission);
        }
    }
}

impl FamilyTab for WorkbenchHdTab {
    fn show(&mut self, ui: &mut egui::Ui, _services: &mut EditorServices<'_>) {
        let names = self.file.as_ref().map_or(&[][..], Document::names);
        layout::show(ui, names);
    }

    fn pending_changes(&self) -> Vec<String> {
        Vec::new()
    }

    fn close_prompt(&mut self, _ui: &mut egui::Ui, _services: &mut EditorServices<'_>) {}

    fn status(&self) -> (&str, Option<&str>) {
        let status = if self.saved {
            "Workbench HD copy saved"
        } else if self.file.is_none() {
            "Open a Workbench HD preset, bank, or bundle"
        } else {
            "Read-only Workbench HD file preview"
        };
        (status, self.error.as_deref())
    }

    fn source_path(&self) -> Option<&Path> {
        self.file.as_ref().map(Document::source)
    }

    fn can_save(&self) -> bool {
        self.file.is_some()
    }

    fn save_copy(&mut self, ctx: &egui::Context, services: &mut EditorServices<'_>) {
        self.request_save_as(ctx, services, None);
    }

    fn actions(
        &mut self,
        ui: &mut egui::Ui,
        _services: &mut EditorServices<'_>,
    ) -> Option<ShellAction> {
        for (kind, label) in [
            (FileKind::Preset, "Open Preset…"),
            (FileKind::Bank, "Open Bank…"),
            (FileKind::Bundle, "Open Bundle…"),
        ] {
            if toolbar_command(ui, label, true).clicked() {
                return Some(kind.open_action());
            }
        }

        let kind = self.file_kind()?;
        let label = match kind {
            FileKind::Preset => "Save As…",
            FileKind::Bank => "Save Bank As…",
            FileKind::Bundle => "Save Bundle As…",
        };
        toolbar_command(ui, label, true)
            .clicked()
            .then_some(kind.save_action())
    }

    fn history_available(&self, _action: HistoryAction) -> bool {
        false
    }
}
