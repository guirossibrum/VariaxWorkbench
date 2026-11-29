use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
use variax_workbench::cli_output::{CommandError, Empty, Envelope, Status};
use variax_workbench::{output, outputln};

use serde::Serialize;
use variax_workbench::{
    cli_actions::WorkbenchCommand as W,
    document::EditorDocument,
    firmware::MAX_CONTAINER_BYTES,
    open_candidate, probe_report,
    rig::{ProductProfile, RoleKind, Session, windows_descriptor},
    session_log::{self, HelpLink, Inspector},
    shell_inspection::{PODXT_MODEL_PACKS, SourceCheckout},
    variax_inspection::{self, FIRST_MODEL_BANK, InspectorView, LAST_MODEL_BANK},
    variax_library::LibraryPreferences,
    variax_models::load_catalog,
    variax_preferences::{self as preferences, EditorFamily, GeneralChanges},
};

pub(super) fn run(command: W, args: &[OsString]) -> Result<(), CommandError> {
    let result = run_shell(command, args);
    if command.spec().arguments.contains("--json")
        && args.iter().any(|arg| arg == "--json")
        && let Err(error) = &result
        && !error.is_stdout_error()
    {
        Envelope::new(error.status, Some(&error.detail), Empty {}).print()?;
        return result.map_err(CommandError::reported);
    }
    result
}

fn run_shell(command: W, args: &[OsString]) -> Result<(), CommandError> {
    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            command.spec().usage()
        ))
    };
    match (command, args) {
        (W::HelpLinks, []) => {
            for link in HelpLink::ALL {
                let (label, url) = link.details();
                outputln!("{label}\t{url}")?;
            }
        }
        (W::RepositoryStatus, _) => {
            let (args, json) = json_option(args);
            let path = match args {
                [] => Path::new(env!("CARGO_MANIFEST_DIR")),
                [path] if is_path(path) => Path::new(path),
                _ => return Err(usage()),
            };
            let status = SourceCheckout::read(path)
                .ok_or("The source checkout status could not be read.")?;
            if json {
                print_json(&status)?;
            } else {
                outputln!(
                    "Current branch: {}\nLast local commit: {}",
                    status.branch,
                    status.commit
                )?;
                outputln!(
                    "Configured remote (origin): {}",
                    status.origin.as_deref().unwrap_or("None")
                )?;
                outputln!("Uncommitted files: {}", status.changed_files)?;
            }
        }
        (W::CheckReportCopy, [cancel]) if cancel == "--cancel" => return super::files::cancelled(),
        (W::CheckReportCopy, [file]) if is_path(file) => report(Path::new(file), None)?,
        (W::CheckReportCopy, [file, flag, output])
            if is_path(file) && flag == "--output" && is_path(output) =>
        {
            report(Path::new(file), Some(Path::new(output)))?;
        }
        (W::DeviceFirmware, [family, file]) if is_path(file) => {
            firmware(family.to_str().unwrap_or_default(), Path::new(file))?;
        }
        (W::HdDescriptor, [file]) if is_path(file) => descriptor(Path::new(file))?,
        (W::EditorHelp, [family, args @ ..]) => {
            let family = match family.to_str() {
                Some("podxt") => EditorFamily::Podxt,
                Some("variax") => EditorFamily::Variax,
                _ => return Err(usage()),
            };
            use variax_workbench::editor_help::{support_url, topics};
            match args {
                [flag] if flag == "--online" => outputln!("{}", support_url(family))?,
                [flag, title] if flag == "--topic" => {
                    let topic = topics(family)
                        .iter()
                        .find(|topic| {
                            title
                                .to_str()
                                .is_some_and(|title| topic.title.eq_ignore_ascii_case(title))
                        })
                        .ok_or_else(usage)?;
                    outputln!("{}\n{}", topic.title, topic.body)?;
                }
                [] => {
                    for topic in topics(family) {
                        outputln!("{}\n{}\n", topic.title, topic.body)?;
                    }
                }
                _ => return Err(usage()),
            }
        }
        (W::VariaxPreferences | W::PodxtPreferences, _) => {
            let family = if command == W::VariaxPreferences {
                EditorFamily::Variax
            } else {
                EditorFamily::Podxt
            };
            let (root, args) = data_dir_option(args);
            let path = preferences_path(root)?;
            let toggle = |value: &OsString| match value.to_str() {
                Some("on") => Ok(true),
                Some("off") => Ok(false),
                _ => Err(usage()),
            };
            let mut changes = GeneralChanges::default();
            match args {
                [cancel] if cancel == "--cancel" => return super::files::cancelled(),
                [cancel, flag] if cancel == "--cancel" && flag == "--json" => {
                    return super::files::cancelled();
                }
                [] => return show_preferences(&path, family, PreferencesOutput::Text),
                [flag] if flag == "--json" => {
                    let output = match family {
                        EditorFamily::Variax => PreferencesOutput::VariaxJson,
                        EditorFamily::Podxt => PreferencesOutput::GeneralJson,
                    };
                    return show_preferences(&path, family, output);
                }
                [general, json]
                    if family == EditorFamily::Variax
                        && general == "--general"
                        && json == "--json" =>
                {
                    return show_preferences(&path, family, PreferencesOutput::GeneralJson);
                }
                [flag] if flag == "--clear-optional-dialogs" => {
                    preferences::clear_optional_dialogs(&path, family)?;
                    outputln!("Optional dialog preferences cleared.")?;
                    return Ok(());
                }
                [flag, author] if flag == "--author" => {
                    changes.default_author = Some(
                        author
                            .to_str()
                            .ok_or("Author must be valid Unicode.")?
                            .to_owned(),
                    );
                }
                [flag, value] if flag == "--startup-help" => {
                    changes.show_help_on_startup = Some(toggle(value)?)
                }
                [flag, value] if flag == "--double-click-opens" => {
                    changes.double_click_opens_editor = Some(toggle(value)?)
                }
                [flag, value] if flag == "--home" && is_path(value) => {
                    changes.library_home =
                        Some(std::path::absolute(value).map_err(|error| error.to_string())?);
                }
                _ => return Err(usage()),
            };
            let author = changes.default_author.is_some();
            preferences::save_general(&path, family, changes)?;
            outputln!(
                "{}",
                if author {
                    "Default author saved."
                } else {
                    "General preferences saved."
                }
            )?;
        }
        (W::VariaxFolder, [kind, options @ ..]) => {
            let artwork = match kind.to_str() {
                Some("artwork") => true,
                Some("body-definitions") => false,
                _ => return Err(usage()),
            };
            let (root, args) = data_dir_option(options);
            match args {
                [cancel] if cancel == "--cancel" => return super::files::cancelled(),
                [flag, folder] if flag == "--set" && is_path(folder) => {
                    let folder = std::path::absolute(folder).map_err(|error| error.to_string())?;
                    if artwork {
                        if !folder.is_dir() {
                            return Err("Choose an existing artwork folder.".into());
                        }
                        preferences::remember_artwork(&preferences_path(root)?, &folder)?;
                    } else {
                        preferences::remember_body_definitions(&preferences_path(root)?, &folder)?;
                    }
                    outputln!("{}", folder.display())?;
                }
                [] => show_folder(root, artwork, false)?,
                [flag] if flag == "--open" => show_folder(root, artwork, true)?,
                _ => return Err(usage()),
            }
        }
        (W::VariaxFactoryArchive, _) => {
            let (root, args) = data_dir_option(args);
            match args {
                [cancel] if cancel == "--cancel" => return super::files::cancelled(),
                [flag, file] if flag == "--set" && is_path(file) => {
                    LibraryPreferences::new(&preferences_path(root)?)
                        .remember_factory_archive(Path::new(file))?;
                    outputln!("Remembered the Variax factory archive.")?;
                }
                [] => {
                    if let Some(archive) =
                        LibraryPreferences::new(&preferences_path(root)?).factory_archive()
                    {
                        outputln!("{}", archive.display())?;
                    } else {
                        outputln!("No available Variax factory archive is configured.")?;
                    }
                }
                _ => return Err(usage()),
            }
        }
        (W::VariaxFactory, [bank, options @ ..]) => {
            let bank = super::variax::index(bank.to_str().unwrap_or_default())
                .map_err(CommandError::usage)?;
            if !(FIRST_MODEL_BANK..=LAST_MODEL_BANK).contains(&bank) {
                return Err(CommandError::usage(format!(
                    "Choose a zero-based model bank from {FIRST_MODEL_BANK} through {LAST_MODEL_BANK}."
                )));
            }
            let (options, json) = json_option(options);
            let (root, args) = data_dir_option(options);
            let archive = match args {
                [] => LibraryPreferences::new(&preferences_path(root)?)
                    .factory_archive()
                    .ok_or("Choose an available, verified Variax 3.10 firmware archive.")?,
                [flag, file] if root.is_none() && flag == "--archive" && is_path(file) => {
                    PathBuf::from(file)
                }
                _ => return Err(usage()),
            };
            factory_reference(bank, &archive, json)?;
        }
        (W::VariaxPanel, [panel, file, options @ ..]) if is_path(file) => {
            let panel = match panel.to_str() {
                Some("body") => Inspector::Body,
                Some("pickups") => Inspector::Pickups,
                Some("controls") => Inspector::Controls,
                _ => return Err(usage()),
            };
            let (options, json) = json_option(options);
            let mut options = options.iter();
            let selection =
                super::variax::take_selection(&mut options).map_err(CommandError::usage)?;
            if !options.as_slice().is_empty() {
                return Err(usage());
            }
            inspector(panel, Path::new(file), selection, json)?;
        }
        (W::PodxtPacks, []) => {
            for (mask, name, _) in PODXT_MODEL_PACKS {
                outputln!("{mask}\t{name}")?;
            }
        }
        _ => return Err(usage()),
    }
    Ok(())
}

fn is_path(value: &OsString) -> bool {
    !value.is_empty() && !value.as_encoded_bytes().starts_with(b"--")
}

fn json_option(args: &[OsString]) -> (&[OsString], bool) {
    match args {
        [args @ .., flag] if flag == "--json" => (args, true),
        _ => (args, false),
    }
}

fn data_dir_option(args: &[OsString]) -> (Option<&Path>, &[OsString]) {
    match args {
        [flag, dir, args @ ..] if flag == "--data-dir" && is_path(dir) => {
            (Some(Path::new(dir)), args)
        }
        _ => (None, args),
    }
}

fn preferences_path(root: Option<&Path>) -> Result<PathBuf, String> {
    let root = match root {
        Some(root) => std::path::absolute(root).map_err(|error| error.to_string())?,
        None => preferences::default_data_root(),
    };
    Ok(root.join("editor-preferences.txt"))
}

enum PreferencesOutput {
    Text,
    VariaxJson,
    GeneralJson,
}

fn show_preferences(
    path: &Path,
    family: EditorFamily,
    output: PreferencesOutput,
) -> Result<(), CommandError> {
    let settings = preferences::load(&family.settings_path(path))?;
    let display = |path: OsString| path.to_string_lossy().into_owned();
    match output {
        PreferencesOutput::VariaxJson => {
            #[derive(Serialize)]
            struct Fields {
                default_author: String,
                artwork: Option<String>,
                body_definitions: Option<String>,
            }
            print_json(&Fields {
                default_author: settings.default_author,
                artwork: settings.artwork.map(display),
                body_definitions: settings.body_definitions.map(display),
            })?;
        }
        PreferencesOutput::GeneralJson => {
            #[derive(Serialize)]
            struct Fields {
                default_author: String,
                show_help_on_startup: bool,
                double_click_opens_editor: bool,
                library_home: Option<String>,
            }
            print_json(&Fields {
                default_author: settings.default_author,
                show_help_on_startup: settings.show_help_on_startup,
                double_click_opens_editor: settings.double_click_opens_editor,
                library_home: settings.library_home.map(display),
            })?;
        }
        PreferencesOutput::Text => {
            outputln!("Default author: {}", settings.default_author)?;
            outputln!("Show help on startup: {}", settings.show_help_on_startup)?;
            outputln!(
                "Double-click opens editor: {}",
                settings.double_click_opens_editor
            )?;
            outputln!(
                "Home directory: {}",
                display_folder(family.library_home(&settings).map(PathBuf::into_os_string))
            )?;
            if family == EditorFamily::Variax {
                outputln!("Artwork override: {}", display_folder(settings.artwork))?;
                outputln!(
                    "Body definitions override: {}",
                    display_folder(settings.body_definitions)
                )?;
            }
        }
    }
    Ok(())
}

fn display_folder(path: Option<OsString>) -> String {
    path.map_or("None".into(), |path| {
        PathBuf::from(path).display().to_string()
    })
}

fn show_folder(root: Option<&Path>, artwork: bool, open: bool) -> Result<(), CommandError> {
    let path = preferences_path(root)?;
    let settings = preferences::load(&preferences::settings_path(&path))?;
    let folder = if artwork {
        let installed = path.with_file_name("artwork");
        let fallback = || {
            if root.is_some() || preferences::absolute_env("VARIAX_WORKBENCH_DATA_DIR").is_some() {
                installed
            } else {
                preferences::default_artwork_from_checkout(
                    installed,
                    Path::new(env!("CARGO_MANIFEST_DIR")),
                )
            }
        };
        Some(settings.artwork.map_or_else(fallback, PathBuf::from))
    } else {
        settings.body_definitions.map(PathBuf::from)
    };
    if let Some(folder) = folder {
        if open {
            session_log::open_folder(&folder)
                .map_err(|error| format!("Could not open editor folder: {error}"))?;
        }
        outputln!("{}", folder.display())?;
    } else if open {
        return Err("Body definitions are bundled. No override folder is configured.".into());
    } else {
        outputln!("Bundled body definitions (no override folder)")?;
    }
    Ok(())
}

fn print_json(value: &impl Serialize) -> Result<(), CommandError> {
    Envelope::new(Status::Ok, None, value).print()
}

fn inspector(
    panel: Inspector,
    path: &Path,
    selection: Option<(usize, usize)>,
    json: bool,
) -> Result<(), CommandError> {
    let mut document = EditorDocument::open(path)?;
    if let Some((bank, slot)) = selection {
        document.select(bank, slot)?;
    }
    let preset = document
        .selected_preset()
        .ok_or("No model is selected. Use --slot BANK SLOT for a library.")?;
    let catalog = load_catalog();
    let view = InspectorView::new(panel, preset, &catalog);
    if json {
        return print_json(&view);
    }
    outputln!("{} · {}", view.preset, view.panel)?;
    if let Some(reason) = view.unavailable {
        outputln!("{reason}")?;
    }
    for model in view.models {
        let enabled = if model.enabled { "enabled" } else { "disabled" };
        outputln!(
            "{:08x}\t{:08x}\t{}\t{enabled}",
            model.slot,
            model.id,
            model.name
        )?;
        for parameter in model.parameters {
            outputln!(
                "  {:08x}\t{}\t{}\t{}\t{}\t0x{:08x}",
                parameter.id,
                parameter.label.unwrap_or("Stored parameter"),
                parameter.value_type,
                parameter.value,
                parameter.unit.unwrap_or(""),
                parameter.bits
            )?;
        }
    }
    Ok(())
}

fn factory_reference(bank: usize, path: &Path, json: bool) -> Result<(), CommandError> {
    let bundle = variax_inspection::factory_bundle(path)?;
    let positions = variax_inspection::position_labels(&bundle, &load_catalog())?;
    let positions = &positions[bank - FIRST_MODEL_BANK];
    let label = line6_devices::family::variax::BANKS[bank];
    if json {
        return print_json(&variax_inspection::FactoryBankView {
            bank,
            name: label,
            positions,
        });
    }
    outputln!("Variax 3.10 factory settings · {label} · bridge to neck")?;
    for (index, position) in positions.iter().enumerate() {
        outputln!("{} · {position}", index + 1)?;
    }
    Ok(())
}

fn report(path: &Path, output: Option<&Path>) -> Result<(), CommandError> {
    let text = probe_report::read_sanitized_report(path)?;
    if let Some(output) = output {
        probe_report::save_sanitized_report(output, &text)?;
        outputln!("Sanitized Device Check report saved.")?;
    } else {
        output!("{text}")?;
    }
    Ok(())
}

fn firmware(family: &str, path: &Path) -> Result<(), CommandError> {
    let session = Session::initial_rig();
    let role = match family {
        "variax" => Some(RoleKind::Guitar),
        "podxt" => Some(RoleKind::Pod),
        "hd500x" => None,
        _ => return Err("Choose variax, podxt or hd500x for offline firmware inspection.".into()),
    };
    let bytes = open_candidate(path, MAX_CONTAINER_BYTES as u64)?;
    if let Some(role) = role {
        let report = session
            .inspect_firmware(role, &bytes)
            .map_err(|error| format!("{error:?}"))?;
        outputln!(
            "Archived {family} firmware\nProduct: 0x{:08x}\nVersion word: 0x{:08x}\nCatalogue applicability: {}",
            report.product_id,
            report.version,
            report.applicability
        )?;
        if let Some(label) = variax_workbench::firmware::observed_version_label(report.version) {
            outputln!("Archived version: {label}")?;
        }
    } else {
        let report = Session::extension(ProductProfile::PodHd500x)
            .and_then(|session| session.inspect_extension_firmware(&bytes))
            .map_err(|error| format!("{error:?}"))?;
        outputln!(
            "FORM/L6FF structure selected for {family}\nDeclared product: 0x{:08x}\nDeclared version word: 0x{:08x}\nCatalogue applicability: {}\nImage: {} bytes, {} regions\nPhysical target: {:?}",
            report.declared_product_id,
            report.declared_version,
            report.catalog_applicability.tag(),
            report.image_bytes,
            report.region_count,
            report.physical_target
        )?;
    }
    outputln!("{}", variax_workbench::firmware::INTEGRITY_STATEMENT)?;
    Ok(())
}

fn descriptor(path: &Path) -> Result<(), CommandError> {
    use windows_descriptor::{CompletionStatus, Inspection, ReturnedBytes};
    let bytes = open_candidate(path, windows_descriptor::DESCRIPTOR_LENGTH as u64)?;
    let result = Session::extension(ProductProfile::PodHd500x)
        .and_then(|session| {
            session.inspect_hd500x_windows_descriptor(ReturnedBytes {
                bytes: &bytes,
                status: CompletionStatus::Success,
                actual_byte_count: Some(bytes.len()),
            })
        })
        .map_err(|error| format!("{error:?}"))?;
    let Inspection::Complete(report) = result else {
        return Err(format!("Offline descriptor rejected: {result:?}").into());
    };
    outputln!(
        "Offline POD HD500X Windows descriptor\nDriver source: {}\nVID: 0x{:04x}\nPID: 0x{:04x}\nDriver record lists: {:?}\nPreflight: {:?}\nHardware status: {:?}\nEndpoint knowledge: {:?}",
        report.source_version,
        report.descriptor.vendor_id,
        report.descriptor.product_id,
        report.driver_record_lists,
        report.hd500x_preflight,
        report.hardware_status,
        report.endpoint_knowledge
    )?;
    Ok(())
}
