//! Source review guard for GUI input that can bypass the typed CLI inventory.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ImplItem, Item, Member};

const REVIEWED: &str = include_str!("../fixtures/gui-cli-parity-reviewed.txt");

#[test]
fn gui_interaction_sites_match_the_reviewed_list() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for directory in ["src/app", "src/rig_check/gui", "src/tools"] {
        sources(&root.join(directory), &mut files);
    }
    for family in fs::read_dir(root.join("src/families")).unwrap() {
        let editor = family.unwrap().path().join("editor");
        if editor.is_dir() {
            sources(&editor, &mut files);
        }
    }

    let mut actual = BTreeSet::new();
    for file in files {
        let relative = file
            .strip_prefix(root)
            .unwrap()
            .iter()
            .map(|part| part.to_str().unwrap())
            .collect::<Vec<_>>()
            .join("/");
        let source = fs::read_to_string(&file).unwrap();
        let sites =
            interaction_sites(&source).unwrap_or_else(|error| panic!("{relative}: {error}"));
        for (scope, operations) in sites {
            let operations = operations
                .into_iter()
                .map(|(operation, count)| {
                    if count == 1 {
                        operation
                    } else {
                        format!("{operation}*{count}")
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            actual.insert(format!("{relative} {scope} {operations}"));
        }
    }

    let reviewed: BTreeSet<_> = REVIEWED
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    if actual != reviewed {
        let added = actual.difference(&reviewed).cloned().collect::<Vec<_>>();
        let removed = reviewed.difference(&actual).cloned().collect::<Vec<_>>();
        panic!(
            "GUI interaction sites changed. Review typed action, session logging, and CLI coverage \
             for each changed site before updating tests/fixtures/gui-cli-parity-reviewed.txt.\n\
             Added or changed:\n{}\nRemoved or changed:\n{}",
            added.join("\n"),
            removed.join("\n"),
        );
    }
}

fn sources(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().and_then(|name| name.to_str()).unwrap();
        if name == "tests" || name.ends_with("_tests") {
            continue;
        }
        if path.is_dir() {
            sources(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

type Sites = BTreeMap<String, BTreeMap<String, usize>>;

#[derive(Default)]
struct Interactions {
    scope: Vec<String>,
    sites: Sites,
}

fn interaction_sites(source: &str) -> syn::Result<Sites> {
    let mut interactions = Interactions::default();
    interactions.visit_file(&syn::parse_file(source)?);
    Ok(interactions.sites)
}

fn test_only(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("test")
            || attribute.path().is_ident("cfg")
                && attribute
                    .parse_args::<syn::Ident>()
                    .is_ok_and(|ident| ident == "test")
    })
}

impl Interactions {
    fn within(&mut self, name: String, visit: impl FnOnce(&mut Self)) {
        self.scope.push(name);
        visit(self);
        self.scope.pop();
    }

    fn record(&mut self, operation: impl Into<String>) {
        let scope = if self.scope.is_empty() {
            "<module>".into()
        } else {
            self.scope.join("::")
        };
        *self
            .sites
            .entry(scope)
            .or_default()
            .entry(operation.into())
            .or_default() += 1;
    }
}

impl<'ast> Visit<'ast> for Interactions {
    fn visit_item(&mut self, item: &'ast Item) {
        match item {
            Item::Fn(function) if !test_only(&function.attrs) => {
                self.within(function.sig.ident.to_string(), |this| {
                    visit::visit_item_fn(this, function);
                });
            }
            Item::Mod(module) if !test_only(&module.attrs) => {
                self.within(module.ident.to_string(), |this| {
                    visit::visit_item_mod(this, module);
                });
            }
            Item::Impl(implementation) if !test_only(&implementation.attrs) => {
                if let syn::Type::Path(ty) = implementation.self_ty.as_ref()
                    && let Some(name) = ty.path.segments.last()
                {
                    self.within(name.ident.to_string(), |this| {
                        visit::visit_item_impl(this, implementation);
                    });
                } else {
                    visit::visit_item_impl(self, implementation);
                }
            }
            Item::Fn(_) | Item::Mod(_) | Item::Impl(_) => {}
            _ => visit::visit_item(self, item),
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        match item {
            ImplItem::Fn(method) if !test_only(&method.attrs) => {
                self.within(method.sig.ident.to_string(), |this| {
                    visit::visit_impl_item_fn(this, method);
                });
            }
            ImplItem::Fn(_) => {}
            _ => visit::visit_impl_item(self, item),
        }
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let method = call.method.to_string();
        if raw_method(&method) {
            self.record(method);
        }
        if call.method == "open"
            && matches!(call.args.first(), Some(Expr::Reference(reference)) if reference.mutability.is_some())
        {
            self.record("open(&mut)");
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let Expr::Path(function) = call.func.as_ref() {
            let mut path = function.path.segments.iter().rev();
            if let Some(name) = path.next() {
                let owner = path.next().map(|segment| segment.ident.to_string());
                let name = name.ident.to_string();
                match (owner.as_deref(), name.as_str()) {
                    (
                        Some(
                            "Button" | "Checkbox" | "RadioButton" | "Slider" | "DragValue"
                            | "TextEdit" | "ComboBox" | "CollapsingHeader",
                        ),
                        "new" | "selectable" | "singleline" | "multiline" | "from_id_salt"
                        | "from_label",
                    ) => self.record(format!("{}::{name}", owner.unwrap())),
                    (Some("Sense"), "click" | "drag" | "click_and_drag") => {
                        self.record(format!("Sense::{name}"))
                    }
                    (Some("Popup"), "menu" | "context_menu" | "from_toggle_button_response") => {
                        self.record(format!("Popup::{name}"));
                    }
                    (_, "button_input" | "click_input") | (Some("chrome"), "close_buttons") => {
                        self.record(name)
                    }
                    _ => {}
                }
            }
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_field(&mut self, field: &'ast syn::ExprField) {
        if let Member::Named(name) = &field.member
            && (name == "changed" || name == "activated")
        {
            self.record(format!("field:{name}"));
        }
        visit::visit_expr_field(self, field);
    }
}

fn raw_method(name: &str) -> bool {
    matches!(
        name,
        "button"
            | "small_button"
            | "image_button"
            | "pod_button"
            | "pod_button_enabled"
            | "menu_button"
            | "context_menu"
            | "collapsing"
            | "checkbox"
            | "radio"
            | "radio_value"
            | "toggle_value"
            | "selectable_label"
            | "selectable_value"
            | "text_edit_singleline"
            | "text_edit_multiline"
            | "hyperlink"
            | "hyperlink_to"
            | "clicked"
            | "clicked_by"
            | "secondary_clicked"
            | "middle_clicked"
            | "double_clicked"
            | "double_clicked_by"
            | "triple_clicked"
            | "triple_clicked_by"
            | "clicked_elsewhere"
            | "primary_clicked"
            | "changed"
            | "dragged"
            | "dragged_by"
            | "drag_started"
            | "drag_started_by"
            | "drag_stopped"
            | "drag_stopped_by"
            | "dragged_id"
            | "drag_stopped_id"
            | "dnd_drag_source"
            | "dnd_drop_zone"
            | "dnd_release_payload"
            | "dnd_set_drag_payload"
            | "key_pressed"
            | "key_released"
            | "key_down"
            | "consume_key"
            | "consume_shortcut"
            | "primary_pressed"
            | "primary_released"
            | "button_pressed"
            | "button_released"
            | "any_pressed"
            | "any_released"
            | "close_requested"
            | "should_close"
    )
}

#[test]
fn guard_detects_multiline_widgets_shortcuts_and_drag_without_counting_comments_or_tests() {
    let found = interaction_sites(
        r#"
        fn toolbar(ui: &mut egui::Ui) {
            // ui.button("Ignore");
            let label = ".clicked()";
            ui
                .button("Open")
                .clicked();
            ui.input_mut(|input| input.consume_key(modifiers, key));
            response.dnd_release_payload::<Drag>();
            ui.checkbox(&mut enabled, label);
        }
        #[cfg(test)]
        mod tests {
            fn fixture() { ui.button("Ignore"); }
        }
        "#,
    )
    .unwrap();
    assert_eq!(
        found,
        BTreeMap::from([(
            "toolbar".into(),
            BTreeMap::from([
                ("button".into(), 1),
                ("clicked".into(), 1),
                ("dnd_release_payload".into(), 1),
                ("consume_key".into(), 1),
                ("checkbox".into(), 1),
            ]),
        )])
    );
}
