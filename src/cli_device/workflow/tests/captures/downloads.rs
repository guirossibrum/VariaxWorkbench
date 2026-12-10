use super::*;
use crate::{
    cli_device::download::{Downloads, Request},
    pod_preset::PodBundleLibrary,
};
use podxt::{BankKind, PodxtRequest};

fn download(
    downloads: &mut Downloads,
    args: &[&str],
    backend: &CaptureBackend,
    inventory: impl FnOnce() -> Vec<Bridge>,
    mut report: impl FnMut(&str, usize, usize),
) -> Result<crate::cli_device::workflow::downloads::Completed, CommandError> {
    let args = args.iter().map(OsString::from).collect::<Vec<_>>();
    crate::cli_device::workflow::downloads::run(
        downloads,
        &Request::parse(&args).unwrap(),
        &Trace::begin(Endpoint::Workbench),
        || Ok(inventory()),
        backend,
        None,
        |event| {
            report(event.state, event.read, event.total);
            Ok(())
        },
    )
}

fn stored(slot: podxt::Location, reply: Option<Vec<u8>>) -> Step {
    (PodxtRequest::Stored(slot).bytes(), reply)
}

#[test]
fn one_checked_link_downloads_each_podxt_bank_in_order() {
    for (option, banks, tag, count) in [
        ("--tone-bank", &BankKind::ALL[..1], b"L6CO", 128),
        ("--library", &BankKind::ALL[..], b"L6BA", 299),
    ] {
        let backend = CaptureBackend::new(vec![pod(std::iter::once(pod_identity())
            .chain(podxt::Location::all(banks).map(|slot| stored(slot, Some(tone_reply()))))
            .collect())]);
        let result = download(
            &mut Downloads::default(),
            &["podxt", option, "--yes"],
            &backend,
            fixture,
            |_, read, total| assert!(read <= total && total == count),
        )
        .unwrap();
        backend.assert_finished(1);
        assert_eq!(result.count, count);
        assert_eq!(result.bridge.id, "8-2.1");
        let bytes = result.download.unwrap().bytes;
        assert_eq!(&bytes[8..12], tag);
        let draft = PodBundleLibrary::parse(bytes).unwrap();
        assert_eq!(draft.entry_count(), count);
        assert_eq!(draft.bank_count(), banks.len());
    }
}

#[test]
fn podxt_startup_refresh_keeps_saved_library_and_separate_edited_copy() {
    use podxt::Global;

    let channel = podxt::Location::new(BankKind::Tones, 17).unwrap();
    let mut edited = tone_reply();
    edited[39 + 13] = (edited[39 + 13] + 1) & 0x7f;
    let script = std::iter::once(pod_identity())
        .chain([(
            PodxtRequest::InstalledPacks.bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 0, 0xf7]),
        )])
        .chain(podxt::Location::all(&BankKind::ALL).map(|slot| stored(slot, Some(tone_reply()))))
        .chain([(
            PodxtRequest::QueryGlobal(Global::CurrentChannel).bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7]),
        )])
        .collect();
    let continuation = vec![
        pod_identity(),
        (
            PodxtRequest::QueryGlobal(Global::Edited).bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x56, 28, 0, 0, 0, 1, 0xf7]),
        ),
        (PodxtRequest::EditBuffer.bytes(), Some(edited.clone())),
    ];
    let backend = CaptureBackend::new(vec![pod(script), pod(continuation)]);
    let result = download(
        &mut Downloads::default(),
        &["podxt", "--startup-refresh", "--yes"],
        &backend,
        fixture,
        |_, read, total| assert!(read <= total && total == 299),
    )
    .unwrap();
    backend.assert_finished(2);
    let capture = result.download.unwrap();
    assert_eq!(capture.selection, Some((0, usize::from(channel.index()))));
    let saved = crate::pod_preset::podxt_tone_from_dump(
        &podxt::EditBuffer::parse(tone_reply()).unwrap(),
        BankKind::Tones,
    )
    .unwrap();
    let edited = crate::pod_preset::podxt_tone_from_dump(
        &podxt::EditBuffer::parse(edited).unwrap(),
        BankKind::Tones,
    )
    .unwrap();
    assert_ne!(saved.as_bytes(), edited.as_bytes());
    assert_eq!(capture.edited_tone.as_deref(), Some(edited.as_bytes()));
    let library = PodBundleLibrary::parse(capture.bytes).unwrap();
    assert_eq!(library.entry_count(), 299);
    assert_eq!(library.bank_count(), 3);
}

#[test]
fn startup_refresh_decides_after_release_and_before_edited_state() {
    use crate::cli_device::download::InitialRefreshDocument;
    use crate::podxt_initial_refresh::Choice;
    use podxt::Global;

    for choice in [
        None,
        Some(Choice::Save),
        Some(Choice::Discard),
        Some(Choice::Cancel),
    ] {
        let first: Vec<_> = std::iter::once(pod_identity())
            .chain([(
                PodxtRequest::InstalledPacks.bytes(),
                Some(vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 0, 0xf7]),
            )])
            .chain(
                podxt::Location::all(&BankKind::ALL).map(|slot| stored(slot, Some(tone_reply()))),
            )
            .chain([(
                PodxtRequest::QueryGlobal(Global::CurrentChannel).bytes(),
                Some(vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7]),
            )])
            .collect();
        let mut scripts = vec![pod(first)];
        if choice == Some(Choice::Cancel) {
            scripts.push(pod(vec![pod_identity(), (tone_reply(), None)]));
        }
        if choice.is_some() {
            scripts.push(pod(vec![
                pod_identity(),
                (
                    PodxtRequest::QueryGlobal(Global::Edited).bytes(),
                    Some(vec![0xf0, 0, 1, 0x0c, 3, 0x56, 28, 0, 0, 0, 0, 0xf7]),
                ),
            ]));
        }
        let backend = CaptureBackend::new(scripts);
        let mut args = vec![
            OsString::from("podxt"),
            OsString::from("--startup-refresh"),
            OsString::from("--yes"),
        ];
        if let Some(choice) = choice {
            args.extend([
                OsString::from("--if-dirty"),
                OsString::from(match choice {
                    Choice::Save => "save",
                    Choice::Discard => "discard",
                    Choice::Cancel => "cancel",
                }),
            ]);
        }
        let request = Request::parse(&args).unwrap();
        let invoked = Cell::new(0);
        let mut resolve = |received, _: Option<&std::path::Path>| {
            assert_eq!(
                backend.state.closed.get(),
                1,
                "the decision must follow checked release"
            );
            assert_eq!(Some(received), choice);
            invoked.set(invoked.get() + 1);
            let payload = (received == Choice::Cancel).then(|| {
                podxt::TonePayload::from_dump(&podxt::EditBuffer::parse(tone_reply()).unwrap())
                    .unwrap()
            });
            Ok((received != Choice::Cancel, payload, None))
        };
        let result = crate::cli_device::workflow::downloads::run(
            &mut Downloads::default(),
            &request,
            &Trace::begin(Endpoint::Workbench),
            || Ok(fixture()),
            &backend,
            Some(InitialRefreshDocument {
                dirty: true,
                resolve: &mut resolve,
            }),
            |_| Ok(()),
        );
        if choice.is_none() {
            assert!(matches!(result, Err(error) if error.to_string().contains("--if-dirty")));
            assert_eq!(invoked.get(), 0);
            backend.assert_finished(1);
        } else {
            let capture = result.unwrap().download.unwrap();
            assert_eq!(capture.selection, Some((0, 17)));
            assert_eq!(invoked.get(), 1);
            backend.assert_finished(if choice == Some(Choice::Cancel) { 3 } else { 2 });
        }
    }
}

#[test]
fn startup_refresh_does_not_ask_or_continue_when_first_release_fails() {
    use crate::cli_device::download::InitialRefreshDocument;
    let script = std::iter::once(pod_identity())
        .chain([(
            PodxtRequest::InstalledPacks.bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 0, 0xf7]),
        )])
        .chain(podxt::Location::all(&BankKind::ALL).map(|slot| stored(slot, Some(tone_reply()))))
        .chain([(
            PodxtRequest::QueryGlobal(podxt::Global::CurrentChannel).bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7]),
        )])
        .collect();
    let mut backend = CaptureBackend::new(vec![pod(script)]);
    backend.state.release_fails = Some(ProductProfile::PodxtLive);
    let args = [
        "podxt",
        "--startup-refresh",
        "--yes",
        "--if-dirty",
        "discard",
    ]
    .map(OsString::from);
    let request = Request::parse(&args).unwrap();
    let mut resolve = |_, _: Option<&std::path::Path>| -> Result<_, String> {
        panic!("decision must not run after failed release")
    };
    let result = crate::cli_device::workflow::downloads::run(
        &mut Downloads::default(),
        &request,
        &Trace::begin(Endpoint::Workbench),
        || Ok(fixture()),
        &backend,
        Some(InitialRefreshDocument {
            dirty: true,
            resolve: &mut resolve,
        }),
        |_| Ok(()),
    );
    assert!(result.is_err());
    backend.assert_finished(1);
}

#[test]
fn startup_refresh_does_not_reopen_after_the_attachment_disappears() {
    let script = std::iter::once(pod_identity())
        .chain([(
            PodxtRequest::InstalledPacks.bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 0, 0xf7]),
        )])
        .chain(podxt::Location::all(&BankKind::ALL).map(|slot| stored(slot, Some(tone_reply()))))
        .chain([(
            PodxtRequest::QueryGlobal(podxt::Global::CurrentChannel).bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7]),
        )])
        .collect();
    let mut backend = CaptureBackend::new(vec![pod(script)]);
    backend.detach_after_release = Some(1);
    let result = download(
        &mut Downloads::default(),
        &["podxt", "--startup-refresh", "--yes"],
        &backend,
        fixture,
        |_, _, _| {},
    );
    assert!(result.is_err());
    backend.assert_finished(1);
}

#[test]
fn closed_stdout_stops_the_download_and_checks_release() {
    let first = podxt::Location::all(&[BankKind::Tones]).next().unwrap();
    for release_failure in [false, true] {
        let mut backend = CaptureBackend::new(vec![pod(vec![
            pod_identity(),
            stored(first, Some(tone_reply())),
        ])]);
        if release_failure {
            backend.state.release_fails = Some(ProductProfile::PodxtLive);
        }
        let request = Request::parse(&["podxt", "--yes", "--json"].map(OsString::from)).unwrap();
        let mut records = Vec::new();
        let error = crate::cli_device::workflow::downloads::run(
            &mut Downloads::default(),
            &request,
            &Trace::begin(Endpoint::Workbench),
            || Ok(fixture()),
            &backend,
            None,
            |event| {
                if event.read == 1 {
                    event.write(
                        DeviceFamily::PodXt,
                        true,
                        &mut crate::cli_output::ClosedPipe,
                    )
                } else {
                    event.write(DeviceFamily::PodXt, true, &mut records)
                }
            },
        )
        .err()
        .expect("a broken pipe prevents publication");
        backend.assert_finished(1);
        assert_eq!(error.is_broken_pipe(), !release_failure, "{error}");
        if release_failure {
            assert!(error.contains("Fake release failed"), "{error}");
        }
        let records = String::from_utf8(records).unwrap();
        assert!(records.contains("reading"));
        assert!(!records.contains("complete"));
    }
}

#[test]
fn podxt_cancel_and_partial_timeout_release_without_publishing() {
    for cancelled in [false, true] {
        let slots = podxt::Location::all(&[BankKind::Tones])
            .take(2)
            .collect::<Vec<_>>();
        let mut script = vec![pod_identity(), stored(slots[0], Some(tone_reply()))];
        if !cancelled {
            script.extend((0..3).map(|_| stored(slots[1], None)));
        }
        let backend = CaptureBackend::new(vec![pod(script)]);
        let mut downloads = Downloads::default();
        let mut events = Vec::new();
        let error = download(
            &mut downloads,
            &["podxt", "--yes"],
            &backend,
            fixture,
            |state, read, total| {
                events.push((state.to_owned(), read, total));
                if cancelled && state == "reading" && read == 1 {
                    backend.state.cancelled.set(true);
                }
            },
        )
        .err()
        .unwrap();
        backend.assert_finished(1);
        assert_eq!(events[events.len() - 2], ("partial".into(), 1, 128));
        let state = if cancelled { "cancelled" } else { "incomplete" };
        assert_eq!(events.last().unwrap().0, state);
        if cancelled {
            assert!(error.contains("cancelled"), "{error}");
        } else {
            assert!(error.contains("pending"), "{error}");
            backend.state.cancelled.set(false);
            let error = download(
                &mut downloads,
                &["podxt", "--yes"],
                &backend,
                fixture,
                |_, _, _| {},
            )
            .err()
            .unwrap();
            assert!(error.contains("route uncertain"), "{error}");
            backend.assert_finished(1);
        }
    }
}

#[test]
fn save_notice_retires_the_podxt_read_before_the_next_slot() {
    let slots = podxt::Location::all(&[BankKind::Tones])
        .take(2)
        .collect::<Vec<_>>();
    let mut reply = tone_reply();
    reply.extend([0xf0, 0, 1, 0x0c, 3, 0x24, 1, 1, 0xf7]);
    let backend = CaptureBackend::new(vec![pod(vec![
        pod_identity(),
        stored(slots[0], Some(tone_reply())),
        stored(slots[1], Some(reply)),
    ])]);
    let mut partial = 0;
    let error = download(
        &mut Downloads::default(),
        &["podxt", "--yes"],
        &backend,
        fixture,
        |state, read, _| {
            if state == "partial" {
                partial = read;
            }
        },
    )
    .err()
    .unwrap();
    backend.assert_finished(1);
    assert_eq!(partial, 1);
    assert!(error.contains("save superseded"), "{error}");
}

#[test]
fn complete_variax_download_retries_checked_preflight_and_restores_original() {
    let missed = (VariaxRequest::Identity.bytes(), None);
    let backend = CaptureBackend::new(vec![
        pod(vec![pod_identity()]),
        guitar(vec![missed.clone(), missed]),
        pod(vec![pod_identity()]),
        guitar(guitar_sweep(false)),
    ]);
    let mut retries = 0;
    let result = download(
        &mut Downloads::default(),
        &["variax", "--yes", "--retry"],
        &backend,
        fixture,
        |state, read, _| {
            if state == "retry_wait" {
                assert_eq!(backend.state.closed.get(), 2);
                assert_eq!(read, 0);
                retries += 1;
            }
        },
    )
    .unwrap();
    assert_eq!(retries, 1);
    assert_eq!(result.count, 60);
    let captured = result.download.unwrap();
    assert_eq!(captured.selection, Some((0, 0)));
    let bundle = crate::bundle::BundleFile::parse(captured.bytes).unwrap();
    assert_eq!(bundle.banks().len(), 12);
    assert!(bundle.banks().iter().all(|bank| bank.presets().len() == 5));
    backend.assert_finished(4);
}

#[test]
fn variax_notice_mid_read_disarms_an_obsolete_sweep() {
    let detach = vec![0xf0, 0, 1, 0x0c, 3, 0x11, 0, 0, 0, 0, 0xf7];
    let mut steps = guitar_sweep(true);
    steps.truncate(8);
    steps[7].1 = Some(detach);
    steps.push((variax::RELEASE_LIBRARY_BRIDGE.to_vec(), None));
    let backend = CaptureBackend::new(vec![pod(vec![pod_identity()]), guitar(steps)]);
    let error = download(
        &mut Downloads::default(),
        &["variax", "--yes", "--retry"],
        &backend,
        fixture,
        |state, _, _| assert_ne!(state, "retry_wait"),
    )
    .err()
    .unwrap();
    assert!(error.contains("disconnected"), "{error}");
    assert!(
        error.contains(crate::editor_download::VARIAX_DOWNLOAD_INCOMPLETE),
        "{error}"
    );
    backend.assert_finished(2);
}

#[test]
fn ambiguous_selection_never_opens_a_link_and_explicit_selection_uses_one_route() {
    let backend = CaptureBackend::default();
    let mut downloads = Downloads::default();
    let error = download(
        &mut downloads,
        &["variax", "--yes", "--retry-guitar"],
        &backend,
        fixture_multiple,
        |_, _, _| {},
    )
    .err()
    .unwrap();
    assert!(error.contains("--unit ID"), "{error}");
    backend.assert_finished(0);

    let backend = CaptureBackend::new(vec![
        pod(vec![pod_identity()]),
        guitar(vec![variax_identity()]),
    ]);
    let candidates = fixture_multiple();
    let id = candidates[1].report(ProductProfile::Variax600).id;
    let path = candidates[1].location.as_ref().unwrap().path.clone();
    let result = download(
        &mut downloads,
        &["variax", "--yes", "--retry-guitar", "--unit", &id],
        &backend,
        || candidates,
        |_, _, _| {},
    )
    .unwrap();
    assert!(result.download.is_none());
    assert_eq!(result.count, 1);
    assert_eq!(
        *backend.state.opened.borrow(),
        [
            (path.clone(), ProductProfile::PodxtLive),
            (path, ProductProfile::Variax600),
        ]
    );
    backend.assert_finished(2);
}

fn fixture_multiple() -> Vec<Bridge> {
    let mut bridges = fixture();
    bridges.push(Bridge {
        standalone_variax: false,
        id: "8-2.2".into(),
        location: Some(Location {
            standalone_variax: false,
            path: "8-2.2".into(),
            address: 11,
        }),
        detail: None,
    });
    bridges
}

#[test]
fn startup_tone_needs_checked_release_and_a_current_attachment_after_the_last_reply() {
    use podxt::Global;
    let channel = (
        PodxtRequest::QueryGlobal(Global::CurrentChannel).bytes(),
        Some(vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7]),
    );
    let script = vec![
        pod_identity(),
        channel.clone(),
        tone(),
        (
            PodxtRequest::InstalledPacks.bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 4, 0xf7]),
        ),
        channel,
    ];
    for state in ["complete", "disconnected", "cleanup_failed"] {
        let mut backend = CaptureBackend::new(vec![pod(script.clone())]);
        if state == "disconnected" {
            backend.detach_after_release = Some(1);
        } else if state == "cleanup_failed" {
            backend.state.release_fails = Some(ProductProfile::PodxtLive);
        }
        let mut last = String::new();
        let result = download(
            &mut Downloads::default(),
            &["podxt", "--startup-tone", "--yes"],
            &backend,
            fixture,
            |event, _, _| last = event.to_owned(),
        );
        if state == "complete" {
            let loaded = result.unwrap().download.unwrap();
            let tone = crate::pod_preset::PodTone::parse(loaded.bytes).unwrap();
            assert_eq!(tone.name(), "Stage");
        } else {
            assert!(result.is_err());
            assert_eq!(last, state);
        }
        backend.assert_finished(1);
    }
}

#[test]
fn edit_buffer_matches_on_linux_and_macos_after_both_metadata_spans_and_release() {
    use variax::procedures;
    let mut steps = vec![
        variax_identity(),
        (vec![0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7], None),
        (VariaxRequest::SessionOn.bytes(), None),
    ];
    let mut settings = [0; variax::span_read::BUFFER_WORDS as usize];
    settings[procedures::METADATA.start / 3] = 0x0044_7261;
    settings[procedures::METADATA.start / 3 + 1] = 0x0066_7400;
    for start in [851, 883] {
        let span = variax::span_read::PresetSpan::new(start, 32).unwrap();
        let mut reply = vec![0xf0, 0, 1, 0x0c, 7, 4, 0x3c];
        for index in span.start()..span.start() + span.count() {
            reply.extend(crate::encode_word(settings[usize::from(index)]).unwrap());
        }
        reply.push(0xf7);
        steps.push((span.bytes(), Some(reply)));
    }
    steps.extend([
        (VariaxRequest::SessionOff.bytes(), None),
        (vec![0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7], None),
    ]);
    let read_on = |route| {
        let mut backend =
            CaptureBackend::new(vec![pod(vec![pod_identity()]), guitar(steps.clone())]);
        backend.variax_route = Some(route);
        let result = download(
            &mut Downloads::default(),
            &["variax", "--edit-buffer", "--yes"],
            &backend,
            fixture,
            |_, _, _| {},
        )
        .unwrap();
        backend.assert_finished(2);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let capture = {
            use crate::cli_device::download::{DownloadTerminal, finish_completed};
            let root = tempfile::tempdir().unwrap();
            let request =
                Request::parse(&["variax", "--edit-buffer", "--yes"].map(OsString::from)).unwrap();
            let mut input = b"n\nquit\n".as_slice();
            let mut errors = Vec::new();
            let completed = finish_completed(
                &request,
                result,
                &Trace::begin(Endpoint::Workbench),
                None,
                Some(root.path()),
                &backend,
                DownloadTerminal {
                    initial: None,
                    input: Some(&mut input),
                    errors: &mut errors,
                },
            );
            completed.startup.unwrap();
            assert_eq!(input, b"quit\n");
            assert!(
                String::from_utf8(errors)
                    .unwrap()
                    .contains("Back up the Variax")
            );
            assert!(crate::startup_backup_decided(root.path(), "variax"));
            assert!(!crate::startup_backup_decided(root.path(), "podxt"));
            backend.assert_finished(2);
            completed.capture
        };
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let capture = result.download;
        crate::preset::PresetFile::parse(capture.unwrap().bytes).unwrap()
    };
    let linux = read_on(RouteClass::LinuxVariaxViaPodxtUsb);
    let macos = read_on(RouteClass::MacVariaxViaPodxtUsb);
    assert_eq!(linux.name(), "Draft");
    assert_eq!(macos.as_bytes(), linux.as_bytes());
}

#[test]
fn edit_buffer_refuses_an_unsupported_open_route_before_guitar_requests() {
    let mut backend = CaptureBackend::new(vec![pod(vec![pod_identity()]), guitar(vec![])]);
    backend.variax_route = Some(RouteClass::Unspecified);
    let mut state = String::new();
    let result = download(
        &mut Downloads::default(),
        &["variax", "--edit-buffer", "--yes"],
        &backend,
        fixture,
        |event, _, _| state = event.to_owned(),
    );
    assert!(result.is_err());
    assert_eq!(state, "refused");
    backend.assert_finished(2);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn standalone_download_uses_the_shared_decision_for_the_verified_attachment() {
    use crate::cli_device::startup_backup;

    let root = tempfile::tempdir().unwrap();
    let backend = CaptureBackend::new(vec![pod(std::iter::once(pod_identity())
        .chain(
            podxt::Location::all(&BankKind::ALL[..1]).map(|slot| stored(slot, Some(tone_reply()))),
        )
        .collect())]);
    let (args, choice) = startup_backup::extract_choice(
        &["podxt", "--tone-bank", "--yes", "--skip-startup-backup"].map(OsString::from),
    )
    .unwrap();
    let request = Request::parse(&args).unwrap();
    let trace = Trace::begin(Endpoint::Workbench);
    let result = crate::cli_device::workflow::downloads::run(
        &mut Downloads::default(),
        &request,
        &trace,
        || Ok(fixture()),
        &backend,
        None,
        |_| Ok(()),
    )
    .unwrap();
    backend.assert_finished(1);
    assert!(!crate::startup_backup_decided(root.path(), "podxt"));
    let report = startup_backup::after_verified(
        request.family,
        &result.bridge,
        root.path(),
        &trace,
        choice.as_ref(),
        &backend,
        |_| panic!("the explicit script choice should not prompt"),
    )
    .unwrap();
    assert!(report.is_none());
    assert!(crate::startup_backup_decided(root.path(), "podxt"));
    assert!(!crate::startup_backup_decided(root.path(), "variax"));
    backend.assert_finished(1);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn session_download_resolves_script_choices_without_consuming_input_or_losing_capture() {
    use crate::cli_device::{
        download::{DownloadTerminal, finish_completed},
        startup_backup,
    };

    for (flag, save_backup) in [
        (None, false),
        (Some("--skip-startup-backup"), false),
        (Some("--startup-backup"), false),
        (Some("--startup-backup"), true),
    ] {
        let root = tempfile::tempdir().unwrap();
        let blocked = root.path().join("not-a-directory");
        std::fs::write(&blocked, b"keep").unwrap();
        let folder = root.path().join("backup");
        let mut args = ["podxt", "--tone-bank", "--yes", "--json"]
            .map(OsString::from)
            .to_vec();
        if let Some(flag) = flag {
            args.push(flag.into());
            if flag == "--startup-backup" {
                let destination = if save_backup { &folder } else { &blocked };
                args.push(destination.as_os_str().into());
            }
        }
        let (args, decision) = startup_backup::extract_choice(&args).unwrap();
        let request = Request::parse(&args).unwrap();
        let trace = Trace::begin(Endpoint::Workbench);
        let mut scripts = vec![pod(std::iter::once(pod_identity())
            .chain(
                podxt::Location::all(&BankKind::ALL[..1])
                    .map(|slot| stored(slot, Some(tone_reply()))),
            )
            .collect())];
        if save_backup {
            let mut backup = pod_start();
            backup.extend(
                podxt::Location::all(&BankKind::ALL).map(|slot| stored(slot, Some(tone_reply()))),
            );
            backup.push(tone());
            scripts.push(pod(backup));
        }
        let mut backend = CaptureBackend::new(scripts);
        backend.preferences = Some(root.path().join("editor-preferences.txt"));
        let mut json = Vec::new();
        let complete = crate::cli_device::workflow::downloads::run(
            &mut Downloads::default(),
            &request,
            &trace,
            || Ok(fixture()),
            &backend,
            None,
            |progress| progress.write(request.family, true, &mut json),
        )
        .unwrap();
        assert_eq!(backend.state.closed.get(), 1);
        let mut input = b"open-downloaded podxt 1\n".as_slice();
        let mut errors = Vec::new();
        let result = finish_completed(
            &request,
            complete,
            &trace,
            decision.as_ref(),
            Some(root.path()),
            &backend,
            DownloadTerminal {
                initial: None,
                input: Some(&mut input),
                errors: &mut errors,
            },
        );
        backend.assert_finished(if save_backup { 2 } else { 1 });
        assert!(
            backend
                .state
                .opened
                .borrow()
                .iter()
                .all(|(path, _)| path == "8-2.1")
        );
        assert_eq!(input, b"open-downloaded podxt 1\n");
        assert!(result.capture.is_some());
        let stdout = String::from_utf8(json).unwrap();
        assert!(!stdout.is_empty());
        assert!(
            stdout
                .lines()
                .all(|line| serde_json::from_str::<serde_json::Value>(line).is_ok())
        );
        let stderr = String::from_utf8(errors).unwrap();
        if save_backup {
            result.startup.unwrap();
            let receipt = backend
                .backup_preferences()
                .unwrap()
                .latest_podxt_library()
                .unwrap();
            assert!(verified_manifest_entries(receipt.folder()).is_ok());
            assert!(folder.read_dir().unwrap().next().is_some());
            assert!(!stderr.contains("First connection"));
        } else if flag == Some("--startup-backup") {
            assert!(result.startup.is_err());
            assert!(!stderr.is_empty());
            assert_eq!(std::fs::read(&blocked).unwrap(), b"keep");
        } else {
            result.startup.unwrap();
            assert_eq!(stderr.contains("First connection"), flag.is_none());
        }
        assert_eq!(
            crate::startup_backup_decided(root.path(), "podxt"),
            save_backup || flag == Some("--skip-startup-backup")
        );
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn injected_command_uses_real_consent_download_and_backup_orchestration() {
    use crate::cli_device::download::DownloadTerminal;
    use std::cell::Cell;

    {
        let choice = "--skip";
        let backend = CaptureBackend::default();
        let discovered = Cell::new(0);
        let mut errors = Vec::new();
        let mut output = Vec::new();
        let args = ["podxt", choice].map(OsString::from);
        let result = Downloads::default()
            .execute_with(
                &args,
                &Trace::begin(Endpoint::Workbench),
                &mut output,
                false,
                (
                    DownloadTerminal {
                        initial: None,
                        input: None,
                        errors: &mut errors,
                    },
                    || Ok(()),
                ),
                |downloads, request, trace, output, decision, terminal| {
                    downloads.execute_approved(
                        request,
                        trace,
                        output,
                        decision,
                        terminal,
                        (
                            || {
                                discovered.set(discovered.get() + 1);
                                Ok(fixture())
                            },
                            &backend,
                            || None,
                        ),
                    )
                },
            )
            .unwrap();
        assert!(result.capture.is_none());
        assert!(result.startup.is_ok());
        assert_eq!(
            result.execution,
            if choice == "--skip" {
                crate::cli_device::DownloadExecution::Skipped
            } else {
                crate::cli_device::DownloadExecution::Cancelled
            }
        );
        assert_eq!(discovered.get(), 0);
        assert!(backend.state.opened.borrow().is_empty());
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains(if choice == "--skip" {
                    "skipped"
                } else {
                    "cancelled"
                })
        );
    }

    for (release_fails, backup_fails, backup_saved, backup_cleanup_failed) in [
        (false, false, false, false),
        (true, false, false, false),
        (false, true, false, false),
        (false, false, true, false),
        (false, false, true, true),
    ] {
        let root = tempfile::tempdir().unwrap();
        let blocked = root.path().join("not-a-directory");
        std::fs::write(&blocked, b"keep").unwrap();
        let mut args = ["podxt", "--tone-bank", "--yes", "--json"]
            .map(OsString::from)
            .to_vec();
        let folder = root.path().join("backup");
        if backup_fails || backup_saved {
            args.push("--startup-backup".into());
            args.push(
                if backup_saved {
                    folder.as_os_str()
                } else {
                    blocked.as_os_str()
                }
                .into(),
            );
        } else {
            args.push("--skip-startup-backup".into());
        }
        let script = std::iter::once(pod_identity())
            .chain(
                podxt::Location::all(&BankKind::ALL[..1])
                    .map(|slot| stored(slot, Some(tone_reply()))),
            )
            .collect();
        let mut scripts = vec![pod(script)];
        if backup_saved {
            let mut backup = pod_start();
            backup.extend(
                podxt::Location::all(&BankKind::ALL).map(|slot| stored(slot, Some(tone_reply()))),
            );
            backup.push(tone());
            scripts.push(pod(backup));
        }
        let mut backend = CaptureBackend::new(scripts);
        backend.preferences = Some(root.path().join("editor-preferences.txt"));
        if release_fails {
            backend.state.release_fails = Some(ProductProfile::PodxtLive);
        }
        if backup_cleanup_failed {
            backend.fail_release_on_close = Some(2);
        }
        let discovered = Cell::new(0);
        let mut errors = Vec::new();
        let mut output = Vec::new();
        let outcome = Downloads::default().execute_with(
            &args,
            &Trace::begin(Endpoint::Workbench),
            &mut output,
            false,
            (
                DownloadTerminal {
                    initial: None,
                    input: None,
                    errors: &mut errors,
                },
                || Ok(()),
            ),
            |downloads, request, trace, output, decision, terminal| {
                downloads.execute_approved(
                    request,
                    trace,
                    output,
                    decision,
                    terminal,
                    (
                        || {
                            discovered.set(discovered.get() + 1);
                            Ok(fixture())
                        },
                        &backend,
                        || Some(root.path().to_path_buf()),
                    ),
                )
            },
        );
        assert_eq!(discovered.get(), 1);
        backend.assert_finished(if backup_saved { 2 } else { 1 });
        let stdout = String::from_utf8(output).unwrap();
        if release_fails {
            let error = outcome.err().unwrap();
            assert_eq!(
                error.execution_failure(),
                crate::cli_output::ExecutionFailure::CleanupFailed
            );
            assert_eq!(error.status, Status::Failed);
            assert_eq!(
                error.resource_state(),
                crate::cli_output::ResourceState::RequiresVerification
            );
            assert!(stdout.contains("cleanup_failed"));
            assert!(!stdout.contains("\"state\":\"complete\""));
        } else {
            let result = outcome.unwrap();
            assert_eq!(
                result.execution,
                crate::cli_device::DownloadExecution::Completed
            );
            assert!(result.capture.is_some());
            assert_eq!(
                result.startup.is_err(),
                backup_fails || backup_cleanup_failed
            );
            assert!(stdout.contains("\"state\":\"complete\""));
            if backup_cleanup_failed {
                let error = result.startup.err().unwrap();
                assert_eq!(
                    error.resource_state(),
                    crate::cli_output::ResourceState::RequiresVerification
                );
                assert_eq!(
                    error.execution_failure(),
                    crate::cli_output::ExecutionFailure::CleanupFailed
                );
            } else if backup_fails {
                assert!(!errors.is_empty());
                assert_eq!(std::fs::read(&blocked).unwrap(), b"keep");
            } else {
                assert!(crate::startup_backup_decided(root.path(), "podxt"));
                if backup_saved {
                    let receipt = backend
                        .backup_preferences()
                        .unwrap()
                        .latest_podxt_library()
                        .unwrap();
                    assert!(verified_manifest_entries(receipt.folder()).is_ok());
                }
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn injected_command_distinguishes_cancellation_from_ordinary_read_failure() {
    use crate::{cli_device::download::DownloadTerminal, cli_output::ExecutionFailure};
    for (cancelled, cleanup_failed) in [(false, false), (true, false), (true, true)] {
        let slot = podxt::Location::all(&[BankKind::Tones]).next().unwrap();
        let script = if cancelled {
            vec![pod_identity(), stored(slot, Some(tone_reply()))]
        } else {
            std::iter::once(pod_identity())
                .chain((0..3).map(|_| stored(slot, None)))
                .collect()
        };
        let mut backend = CaptureBackend::new(vec![pod(script)]);
        if cancelled {
            backend.state.cancel_on = Some(PodxtRequest::Stored(slot).bytes());
        }
        if cleanup_failed {
            backend.fail_release_on_close = Some(1);
        }
        let args = ["podxt", "--yes", "--json", "--skip-startup-backup"].map(OsString::from);
        let mut output = Vec::new();
        let mut errors = Vec::new();
        let result = Downloads::default().execute_with(
            &args,
            &Trace::begin(Endpoint::Workbench),
            &mut output,
            false,
            (
                DownloadTerminal {
                    initial: None,
                    input: None,
                    errors: &mut errors,
                },
                || Ok(()),
            ),
            |downloads, request, trace, output, decision, terminal| {
                downloads.execute_approved(
                    request,
                    trace,
                    output,
                    decision,
                    terminal,
                    (|| Ok(fixture()), &backend, || None),
                )
            },
        );
        let error = result
            .err()
            .expect("incomplete reads do not publish a capture");
        assert_eq!(
            error.execution_failure(),
            if cleanup_failed {
                ExecutionFailure::CleanupFailed
            } else if cancelled {
                ExecutionFailure::Cancelled
            } else {
                ExecutionFailure::Failed
            }
        );
        assert_eq!(
            error.resource_state(),
            crate::cli_output::ResourceState::RequiresVerification
        );
        assert_eq!(
            error.status,
            if cleanup_failed {
                Status::Failed
            } else if cancelled {
                Status::Cancelled
            } else {
                Status::Incomplete
            }
        );
        backend.assert_finished(1);
        assert!(
            !String::from_utf8(output)
                .unwrap()
                .contains("\"state\":\"complete\"")
        );
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn injected_clean_cancellation_after_reply_does_not_quarantine_resource() {
    use crate::{
        cli_device::download::DownloadTerminal,
        cli_output::{ExecutionFailure, ResourceState},
    };
    use std::io::Write;
    struct StopAfterRead<'a> {
        bytes: Vec<u8>,
        stop: &'a Cell<bool>,
    }
    impl Write for StopAfterRead<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.bytes.extend_from_slice(bytes);
            if self
                .bytes
                .windows(b"\"state\":\"reading\"".len())
                .any(|window| window == b"\"state\":\"reading\"")
                && self
                    .bytes
                    .windows(b"\"read\":1".len())
                    .any(|window| window == b"\"read\":1")
            {
                self.stop.set(true);
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let slot = podxt::Location::all(&[BankKind::Tones]).next().unwrap();
    let backend = CaptureBackend::new(vec![pod(vec![
        pod_identity(),
        stored(slot, Some(tone_reply())),
    ])]);
    let args = ["podxt", "--yes", "--json", "--skip-startup-backup"].map(OsString::from);
    let mut output = StopAfterRead {
        bytes: Vec::new(),
        stop: &backend.state.cancelled,
    };
    let mut errors = Vec::new();
    let result = Downloads::default().execute_with(
        &args,
        &Trace::begin(Endpoint::Workbench),
        &mut output,
        false,
        (
            DownloadTerminal {
                initial: None,
                input: None,
                errors: &mut errors,
            },
            || Ok(()),
        ),
        |downloads, request, trace, output, decision, terminal| {
            downloads.execute_approved(
                request,
                trace,
                output,
                decision,
                terminal,
                (|| Ok(fixture()), &backend, || None),
            )
        },
    );
    let error = result.err().expect("the read was cancelled");
    assert_eq!(error.execution_failure(), ExecutionFailure::Cancelled);
    assert_eq!(error.resource_state(), ResourceState::NoUncertaintyObserved);
    backend.assert_finished(1);
}

#[cfg(feature = "gui")]
mod group_fixture_tests {
    use super::*;
    use crate::{
        cli_device::download::DownloadTerminal,
        editor::{
            detection::{DeviceKey, fixture_device_key},
            shell::fixture_group::{self as group, Binding, Decision, Execution, Item, Member},
        },
    };
    use std::{
        cell::{Cell, RefCell},
        collections::BTreeSet,
        io::Write,
    };

    #[derive(Clone, Copy, Eq, PartialEq)]
    enum Mode {
        Normal,
        CancelClean,
        CancelPending,
        Interrupt,
    }

    fn key(path: &str, generation: u64, family: &'static str) -> DeviceKey {
        fixture_device_key(
            path,
            if path == "8-2.1" { 7 } else { 11 },
            generation,
            None,
            family,
            (family == "variax").then_some(90 + generation),
        )
    }
    fn binding(key: DeviceKey) -> Binding {
        Binding {
            unit: format!("{}:{}", key.family_id, key.attachment.path),
            key,
        }
    }
    fn member(key: &DeviceKey, decision: Decision) -> Member {
        Member {
            binding: binding(key.clone()),
            decision,
        }
    }
    fn pod_complete() -> ScriptedLink {
        pod(std::iter::once(pod_identity())
            .chain(
                podxt::Location::all(&BankKind::ALL[..1])
                    .map(|slot| stored(slot, Some(tone_reply()))),
            )
            .collect())
    }
    fn pod_partial() -> ScriptedLink {
        let slot = podxt::Location::all(&[BankKind::Tones]).next().unwrap();
        pod(vec![pod_identity(), stored(slot, Some(tone_reply()))])
    }
    struct ProgressWriter<'a> {
        bytes: Vec<u8>,
        cancel: Option<&'a Cell<bool>>,
    }
    impl Write for ProgressWriter<'_> {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.bytes.extend_from_slice(data);
            if let Some(cancel) = self.cancel
                && self
                    .bytes
                    .windows(b"\"state\":\"reading\"".len())
                    .any(|w| w == b"\"state\":\"reading\"")
                && self
                    .bytes
                    .windows(b"\"read\":1".len())
                    .any(|w| w == b"\"read\":1")
            {
                cancel.set(true);
            }
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    fn execute(
        downloads: &mut Downloads,
        member: &Member,
        backend: &mut CaptureBackend,
        mode: Mode,
    ) -> Execution {
        // Explicit fake binding: the current full DeviceKey was admitted by
        // the coordinator, and its coordinates must match the injected bridge.
        let inventory = fixture_multiple();
        let (path, address) = member.binding.key.attachment.usb_location().unwrap();
        let bridge = inventory.iter().find(|bridge| bridge.id == path).unwrap();
        let location = bridge.location.as_ref().unwrap();
        assert_eq!((location.path.as_str(), location.address), (path, address));
        backend.state.cancelled.set(false);
        backend.state.cancel_on = if mode == Mode::CancelPending {
            Some(
                PodxtRequest::Stored(podxt::Location::all(&[BankKind::Tones]).next().unwrap())
                    .bytes(),
            )
        } else {
            None
        };
        let choice = match member.decision {
            Decision::Read => "--yes",
            Decision::Skip => "--skip",
            Decision::Cancel => "--cancel",
        };
        let args = [
            member.binding.key.family_id,
            "--unit",
            member.binding.unit.as_str(),
            choice,
            "--json",
            "--skip-startup-backup",
        ]
        .map(OsString::from);
        let mut output = ProgressWriter {
            bytes: Vec::new(),
            cancel: matches!(mode, Mode::CancelClean | Mode::Interrupt)
                .then_some(&backend.state.cancelled),
        };
        let mut errors = Vec::new();
        let result = downloads.execute_with(
            &args,
            &Trace::begin(Endpoint::Workbench),
            &mut output,
            false,
            (
                DownloadTerminal {
                    initial: None,
                    input: None,
                    errors: &mut errors,
                },
                || Ok(()),
            ),
            |downloads, request, trace, output, decision, terminal| {
                downloads.execute_approved(
                    request,
                    trace,
                    output,
                    decision,
                    terminal,
                    (|| Ok(inventory), &*backend, || None),
                )
            },
        );
        Execution {
            result,
            interrupted: mode == Mode::Interrupt,
        }
    }

    #[test]
    fn group_exact_bindings_keep_successes_and_block_only_failed_resource() {
        let a = key("8-2.1", 1, "podxt");
        let ag = key("8-2.1", 1, "variax");
        let b = key("8-2.2", 2, "podxt");
        let bg = key("8-2.2", 2, "variax");
        let snapshot: Vec<_> = [&a, &b, &bg, &ag]
            .into_iter()
            .cloned()
            .map(binding)
            .collect();
        let current: BTreeSet<_> = snapshot.iter().map(|b| b.key.clone()).collect();
        let members = vec![
            member(&a, Decision::Read),
            member(&b, Decision::Read),
            member(&bg, Decision::Read),
            member(&ag, Decision::Read),
        ];
        let mut backend = CaptureBackend::new(vec![
            pod_complete(),
            pod_complete(),
            pod(vec![pod_identity()]),
            guitar(guitar_sweep(false)),
        ]);
        backend.fail_release_on_close = Some(2);
        let opened = RefCell::new(Vec::new());
        let outcome = group::run(
            &mut Downloads::default(),
            &snapshot,
            &members,
            |key| current.contains(key),
            |key| {
                let mut opened = opened.borrow_mut();
                opened.push(key.clone());
                Some(opened.len())
            },
            |downloads, member| execute(downloads, member, &mut backend, Mode::Normal),
        )
        .unwrap();
        assert_eq!(outcome.first_opened, Some(1));
        assert!(
            matches!(&outcome.items[0], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        assert!(
            matches!(&outcome.items[1], Item::Executed(e) if e.result.as_ref().err().unwrap().resource_state() == crate::cli_output::ResourceState::RequiresVerification)
        );
        assert!(matches!(&outcome.items[2], Item::Blocked));
        assert!(
            matches!(&outcome.items[3], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        assert_eq!(*opened.borrow(), vec![a.clone(), b.clone(), ag.clone()]);
        assert_eq!(
            backend
                .state
                .opened
                .borrow()
                .iter()
                .map(|entry| entry.0.as_str())
                .collect::<Vec<_>>(),
            ["8-2.1", "8-2.2", "8-2.1", "8-2.1"]
        );
        backend.assert_finished(4);
    }

    #[test]
    fn group_skip_cancel_never_open_and_rejects_stale_or_unbound_preflight() {
        let a = key("8-2.1", 1, "podxt");
        let ag = key("8-2.1", 1, "variax");
        let snapshot: Vec<_> = [&a, &ag].into_iter().cloned().map(binding).collect();
        let current: BTreeSet<_> = snapshot.iter().map(|b| b.key.clone()).collect();
        let members = [member(&a, Decision::Skip), member(&ag, Decision::Cancel)];
        let mut backend = CaptureBackend::default();
        let outcome = group::run(
            &mut Downloads::default(),
            &snapshot,
            &members,
            |key| current.contains(key),
            |_| -> Option<usize> { panic!("skip/cancel must not open") },
            |downloads, member| execute(downloads, member, &mut backend, Mode::Normal),
        )
        .unwrap();
        assert_eq!(outcome.first_opened, None);
        assert!(
            matches!(&outcome.items[0], Item::Executed(e) if e.result.as_ref().unwrap().execution == crate::cli_device::DownloadExecution::Skipped)
        );
        assert!(matches!(&outcome.items[1], Item::Executed(e) if e.result.is_err()));
        backend.assert_finished(0);
        let mut bad = member(&a, Decision::Read);
        bad.binding.unit = "podxt:8-2.2".into();
        assert!(
            group::run(
                &mut Downloads::default(),
                &snapshot,
                &[bad],
                |_| true,
                |_| -> Option<usize> { panic!("unbound must not open") },
                |_, _| panic!("unbound must not execute")
            )
            .is_err()
        );
        for invalid in [
            vec![member(&a, Decision::Read), member(&a, Decision::Read)],
            vec![member(&ag, Decision::Read), member(&a, Decision::Read)],
        ] {
            assert!(
                group::run(
                    &mut Downloads::default(),
                    &snapshot,
                    &invalid,
                    |_| true,
                    |_| -> Option<usize> { panic!("invalid order or duplicate opened") },
                    |_, _| panic!("invalid order or duplicate executed"),
                )
                .is_err()
            );
        }
        let same_route_new_generation = key("8-2.1", 3, "podxt");
        let ambiguous_snapshot = [binding(a.clone()), binding(same_route_new_generation)];
        assert!(
            group::run(
                &mut Downloads::default(),
                &ambiguous_snapshot,
                &[member(&a, Decision::Read)],
                |_| true,
                |_| -> Option<usize> { panic!("ambiguous unit opened") },
                |_, _| panic!("ambiguous unit executed"),
            )
            .is_err()
        );
        assert!(
            group::run(
                &mut Downloads::default(),
                &snapshot,
                &[member(&a, Decision::Read)],
                |_| false,
                |_| -> Option<usize> { panic!("stale must not open") },
                |_, _| panic!("stale must not execute")
            )
            .is_err()
        );
    }

    #[test]
    fn group_open_failure_keeps_first_successful_focus_separate_from_capture() {
        let a = key("8-2.1", 1, "podxt");
        let b = key("8-2.2", 2, "podxt");
        let snapshot: Vec<_> = [&a, &b].into_iter().cloned().map(binding).collect();
        let members = [member(&a, Decision::Read), member(&b, Decision::Read)];
        let mut backend = CaptureBackend::new(vec![pod_complete()]);
        let outcome = group::run(
            &mut Downloads::default(),
            &snapshot,
            &members,
            |_| true,
            |key| if *key == a { None } else { Some(42) },
            |downloads, member| execute(downloads, member, &mut backend, Mode::Normal),
        )
        .unwrap();
        assert_eq!(outcome.first_opened, Some(42));
        assert!(matches!(&outcome.items[0], Item::OpenFailed));
        assert!(
            matches!(&outcome.items[1], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        backend.assert_finished(1);
    }

    #[test]
    fn group_focus_stays_on_first_open_even_when_its_capture_fails() {
        let a = key("8-2.1", 1, "podxt");
        let b = key("8-2.2", 2, "podxt");
        let snapshot: Vec<_> = [&a, &b].into_iter().cloned().map(binding).collect();
        let members = [member(&a, Decision::Read), member(&b, Decision::Read)];
        let mut backend = CaptureBackend::new(vec![pod_complete(), pod_complete()]);
        backend.fail_release_on_close = Some(1);
        let opened = Cell::new(0);
        let outcome = group::run(
            &mut Downloads::default(),
            &snapshot,
            &members,
            |_| true,
            |_| {
                opened.set(opened.get() + 1);
                Some(opened.get())
            },
            |downloads, member| execute(downloads, member, &mut backend, Mode::Normal),
        )
        .unwrap();
        assert_eq!(outcome.first_opened, Some(1));
        assert!(matches!(&outcome.items[0], Item::Executed(e) if e.result.is_err()));
        assert!(
            matches!(&outcome.items[1], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        backend.assert_finished(2);
    }

    #[test]
    fn group_rejects_mac_registry_replacement_before_any_open() {
        let old = fixture_device_key("8-2.1", 7, 1, Some(30), "podxt", None);
        let new = fixture_device_key("8-2.1", 7, 2, Some(31), "podxt", None);
        assert_eq!(old.attachment.usb_location(), new.attachment.usb_location());
        let snapshot = [binding(old.clone())];
        let members = [member(&old, Decision::Read)];
        assert!(
            group::run(
                &mut Downloads::default(),
                &snapshot,
                &members,
                |key| *key == new,
                |_| -> Option<usize> { panic!("stale registry opened") },
                |_, _| panic!("stale registry executed"),
            )
            .is_err()
        );
    }

    #[test]
    fn group_clean_and_pending_cancellation_diverge_while_independent_work_continues() {
        for pending in [false, true] {
            let a = key("8-2.1", 1, "podxt");
            let ag = key("8-2.1", 1, "variax");
            let b = key("8-2.2", 2, "podxt");
            let snapshot: Vec<_> = [&a, &ag, &b].into_iter().cloned().map(binding).collect();
            let current: BTreeSet<_> = snapshot.iter().map(|b| b.key.clone()).collect();
            let members = [
                member(&a, Decision::Read),
                member(&ag, Decision::Read),
                member(&b, Decision::Read),
            ];
            let mut scripts = vec![pod_partial()];
            if !pending {
                scripts.extend([pod(vec![pod_identity()]), guitar(guitar_sweep(false))]);
            }
            scripts.push(pod_complete());
            let mut backend = CaptureBackend::new(scripts);
            let opened = RefCell::new(Vec::new());
            let outcome = group::run(
                &mut Downloads::default(),
                &snapshot,
                &members,
                |key| current.contains(key),
                |key| {
                    let mut opened = opened.borrow_mut();
                    opened.push(key.clone());
                    Some(opened.len())
                },
                |downloads, member| {
                    let mode = if member.binding.key == a {
                        if pending {
                            Mode::CancelPending
                        } else {
                            Mode::CancelClean
                        }
                    } else {
                        Mode::Normal
                    };
                    execute(downloads, member, &mut backend, mode)
                },
            )
            .unwrap();
            assert_eq!(outcome.first_opened, Some(1));
            assert!(
                matches!(&outcome.items[0], Item::Executed(e) if e.result.as_ref().err().unwrap().execution_failure() == crate::cli_output::ExecutionFailure::Cancelled)
            );
            if pending {
                assert!(matches!(&outcome.items[1], Item::Blocked));
            } else {
                assert!(
                    matches!(&outcome.items[1], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
                );
            }
            assert!(
                matches!(&outcome.items[2], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
            );
            backend.assert_finished(if pending { 2 } else { 4 });
        }
    }

    #[test]
    fn group_interruption_stops_queue_after_cleanup_and_retains_earlier_capture() {
        let a = key("8-2.1", 1, "podxt");
        let ag = key("8-2.1", 1, "variax");
        let b = key("8-2.2", 2, "podxt");
        let bg = key("8-2.2", 2, "variax");
        let snapshot: Vec<_> = [&b, &a, &ag, &bg]
            .into_iter()
            .cloned()
            .map(binding)
            .collect();
        let current: BTreeSet<_> = snapshot.iter().map(|b| b.key.clone()).collect();
        let members = [
            member(&b, Decision::Read),
            member(&a, Decision::Read),
            member(&ag, Decision::Read),
            member(&bg, Decision::Read),
        ];
        let mut backend = CaptureBackend::new(vec![pod_complete(), pod_partial()]);
        let outcome = group::run(
            &mut Downloads::default(),
            &snapshot,
            &members,
            |key| current.contains(key),
            |_| Some(99),
            |downloads, member| {
                let mode = if member.binding.key == a {
                    Mode::Interrupt
                } else {
                    Mode::Normal
                };
                execute(downloads, member, &mut backend, mode)
            },
        )
        .unwrap();
        assert_eq!(outcome.first_opened, Some(99));
        assert!(
            matches!(&outcome.items[0], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        assert!(
            matches!(&outcome.items[1], Item::Executed(e) if e.interrupted && e.result.as_ref().err().unwrap().execution_failure() == crate::cli_output::ExecutionFailure::Cancelled)
        );
        assert!(matches!(&outcome.items[2], Item::Interrupted));
        assert!(matches!(&outcome.items[3], Item::Interrupted));
        backend.assert_finished(2);
    }

    #[test]
    fn group_observed_replacement_cannot_substitute_reused_coordinates() {
        let a = key("8-2.1", 1, "podxt");
        let ag = key("8-2.1", 1, "variax");
        let b = key("8-2.2", 2, "podxt");
        let new_a = key("8-2.1", 3, "podxt");
        let new_ag = key("8-2.1", 3, "variax");
        assert_eq!(a.attachment.usb_location(), new_a.attachment.usb_location());
        assert_ne!(a, new_a);
        let snapshot: Vec<_> = [&a, &ag, &b].into_iter().cloned().map(binding).collect();
        let current = RefCell::new(
            snapshot
                .iter()
                .map(|b| b.key.clone())
                .collect::<BTreeSet<_>>(),
        );
        let members = [
            member(&a, Decision::Read),
            member(&ag, Decision::Read),
            member(&b, Decision::Read),
        ];
        let mut backend = CaptureBackend::new(vec![pod_complete(), pod_complete()]);
        let outcome = group::run(
            &mut Downloads::default(),
            &snapshot,
            &members,
            |key| current.borrow().contains(key),
            |_| Some(1),
            |downloads, member| {
                let result = execute(downloads, member, &mut backend, Mode::Normal);
                if member.binding.key == a {
                    let mut now = current.borrow_mut();
                    now.remove(&a);
                    now.remove(&ag);
                    now.insert(new_a.clone());
                    now.insert(new_ag.clone());
                }
                result
            },
        )
        .unwrap();
        assert!(
            matches!(&outcome.items[0], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        assert!(matches!(&outcome.items[1], Item::Stale));
        assert!(
            matches!(&outcome.items[2], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        backend.assert_finished(2);

        // A separate invocation may use a newly supplied verified snapshot;
        // the old fixed invocation never substitutes this generation.
        let next_snapshot = [binding(new_a), binding(new_ag.clone())];
        let mut next_backend =
            CaptureBackend::new(vec![pod(vec![pod_identity()]), guitar(guitar_sweep(false))]);
        let next = group::run(
            &mut Downloads::default(),
            &next_snapshot,
            &[member(&new_ag, Decision::Read)],
            |key| current.borrow().contains(key),
            |_| Some(2),
            |downloads, member| execute(downloads, member, &mut next_backend, Mode::Normal),
        )
        .unwrap();
        assert!(
            matches!(&next.items[0], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        next_backend.assert_finished(2);
    }

    fn mac_key(
        path: &str,
        generation: u64,
        registry: u64,
        family: &'static str,
        linked: Option<u64>,
    ) -> DeviceKey {
        fixture_device_key(
            path,
            if path == "8-2.1" { 7 } else { 11 },
            generation,
            Some(registry),
            family,
            linked,
        )
    }

    fn fake_checked_open(
        before_claim: &mut dyn FnMut() -> Result<(), CommandError>,
        events: &RefCell<Vec<&'static str>>,
        after_open: impl FnOnce(),
        fail_release: bool,
    ) -> Result<(), CommandError> {
        use crate::cli_output::ExecutionFailure;
        events.borrow_mut().push("open");
        let fake = Fake::default();
        let link = Script {
            fake: &fake,
            path: Path::VariaxViaPodxt,
            route: RouteClass::MacVariaxViaPodxtUsb,
            steps: VecDeque::new(),
            queued: None,
            elapsed: Duration::ZERO,
        };
        let trace = Trace::begin(Endpoint::Variax);
        let result = checked_link(
            link,
            &trace,
            |_| {
                after_open();
                before_claim().map_err(|error| Failure::refused(error.detail))?;
                events.borrow_mut().extend(["claim", "transfer"]);
                Ok(())
            },
            |_| {
                events.borrow_mut().push("release");
                if fail_release {
                    Err("fake checked close failed".into())
                } else {
                    Ok(())
                }
            },
        );
        result.map_err(|failure| {
            let kind = match failure.state {
                State::CleanupFailed => ExecutionFailure::CleanupFailed,
                State::Cancelled => ExecutionFailure::Cancelled,
                _ => ExecutionFailure::Failed,
            };
            CommandError::new(failure.state.status(), failure.detail).with_execution_failure(kind)
        })
    }

    #[test]
    fn admission_rechecks_registry_after_wait_and_fails_closed_without_linux_lifetime_proof() {
        use crate::editor::shell::fixture_admission as admission;
        let parent = mac_key("8-2.1", 1, 30, "podxt", None);
        let guitar = mac_key("8-2.1", 1, 30, "variax", Some(91));
        let snapshot = [binding(parent.clone()), binding(guitar.clone())];
        let selected = binding(guitar.clone());
        let bound = admission::bind(&snapshot, &selected).unwrap();
        let observed_registry = Cell::new(Some(30));
        let events = RefCell::new(Vec::new());
        let result = admission::acquire(
            &bound,
            |_| true,
            || observed_registry.get(),
            || {
                observed_registry.set(Some(31));
                Ok(())
            },
            |before| fake_checked_open(before, &events, || {}, false),
        );
        assert!(result.is_err());
        assert!(
            events.borrow().is_empty(),
            "replacement must fail before opening"
        );

        let linux_parent = key("8-2.1", 1, "podxt");
        let linux_guitar = key("8-2.1", 1, "variax");
        let replacement = key("8-2.1", 2, "variax");
        let replacement_parent = key("8-2.1", 2, "podxt");
        assert_eq!(
            linux_guitar.attachment.usb_location(),
            replacement.attachment.usb_location()
        );
        assert_ne!(linux_guitar, replacement);
        let linux_snapshot = [binding(linux_parent), binding(linux_guitar.clone())];
        let bound = admission::bind(&linux_snapshot, &binding(linux_guitar)).unwrap();
        let after_replacement = BTreeSet::from([replacement_parent, replacement]);
        let result = admission::acquire(
            &bound,
            |key| after_replacement.contains(key),
            || panic!("no Linux selection-time lifetime observation exists"),
            || panic!("must refuse before waiting or sampling inode"),
            |_| panic!("must not open or claim"),
        );
        assert!(result.err().unwrap().detail.contains("lifetime proof"));
    }

    #[test]
    fn admission_checks_linked_generation_after_open_and_checks_cleanup() {
        use crate::{
            cli_output::{ExecutionFailure, ResourceState},
            editor::shell::fixture_admission as admission,
        };
        for fail_release in [false, true] {
            let parent = mac_key("8-2.1", 1, 30, "podxt", None);
            let guitar = mac_key("8-2.1", 1, 30, "variax", Some(91));
            let replacement = mac_key("8-2.1", 1, 30, "variax", Some(92));
            let snapshot = [binding(parent.clone()), binding(guitar.clone())];
            let bound = admission::bind(&snapshot, &binding(guitar.clone())).unwrap();
            let current = RefCell::new(BTreeSet::from([parent, guitar.clone()]));
            let events = RefCell::new(Vec::new());
            let result = admission::acquire(
                &bound,
                |key| current.borrow().contains(key),
                || Some(30),
                || Ok(()),
                |before| {
                    fake_checked_open(
                        before,
                        &events,
                        || {
                            let mut now = current.borrow_mut();
                            now.remove(&guitar);
                            now.insert(replacement);
                        },
                        fail_release,
                    )
                },
            );
            let error = result.unwrap_err();
            assert_eq!(*events.borrow(), ["open", "release"]);
            assert_eq!(
                error.execution_failure(),
                if fail_release {
                    ExecutionFailure::CleanupFailed
                } else {
                    ExecutionFailure::Failed
                }
            );
            assert_eq!(
                error.resource_state(),
                if fail_release {
                    ResourceState::RequiresVerification
                } else {
                    ResourceState::NoUncertaintyObserved
                }
            );
        }
    }

    #[test]
    fn admission_rechecks_registry_at_open_handle_before_claim() {
        use crate::editor::shell::fixture_admission as admission;
        let parent = mac_key("8-2.1", 1, 30, "podxt", None);
        let guitar = mac_key("8-2.1", 1, 30, "variax", Some(91));
        let snapshot = [binding(parent), binding(guitar.clone())];
        let bound = admission::bind(&snapshot, &binding(guitar)).unwrap();
        let registry = Cell::new(Some(30));
        let events = RefCell::new(Vec::new());
        let result = admission::acquire(
            &bound,
            |_| true,
            || registry.get(),
            || Ok(()),
            |before| fake_checked_open(before, &events, || registry.set(Some(31)), false),
        );
        assert!(result.is_err());
        assert_eq!(*events.borrow(), ["open", "release"]);
    }

    #[test]
    fn admission_accepts_exact_current_key_and_rejects_missing_or_ambiguous_bindings() {
        use crate::editor::shell::fixture_admission as admission;
        let parent = mac_key("8-2.1", 1, 30, "podxt", None);
        let guitar = mac_key("8-2.1", 1, 30, "variax", Some(91));
        let snapshot = [binding(parent.clone()), binding(guitar.clone())];
        let selected = binding(guitar.clone());
        assert!(admission::bind(&[binding(guitar.clone())], &selected).is_err());
        assert!(
            admission::bind(
                &[binding(parent), binding(guitar.clone()), binding(guitar)],
                &selected
            )
            .is_err()
        );
        let bound = admission::bind(&snapshot, &selected).unwrap();
        let events = RefCell::new(Vec::new());
        admission::acquire(
            &bound,
            |_| true,
            || Some(30),
            || Ok(()),
            |before| fake_checked_open(before, &events, || {}, false),
        )
        .unwrap();
        assert_eq!(*events.borrow(), ["open", "claim", "transfer", "release"]);
        let error =
            admission::acquire(&bound, |_| true, || Some(30), || Ok(()), |_| Ok(())).unwrap_err();
        assert!(error.detail.contains("omitted the pre-claim check"));
    }

    #[test]
    fn admission_cleanup_failure_blocks_paired_group_and_keeps_independent_captures() {
        use crate::{cli_output::ResourceState, editor::shell::fixture_admission as admission};
        let a = mac_key("8-2.1", 1, 30, "podxt", None);
        let ag = mac_key("8-2.1", 1, 30, "variax", Some(91));
        let replacement = mac_key("8-2.1", 1, 30, "variax", Some(92));
        let b = key("8-2.2", 2, "podxt");
        let bg = key("8-2.2", 2, "variax");
        let snapshot: Vec<_> = [&b, &ag, &a, &bg]
            .into_iter()
            .cloned()
            .map(binding)
            .collect();
        let current = RefCell::new(
            snapshot
                .iter()
                .map(|b| b.key.clone())
                .collect::<BTreeSet<_>>(),
        );
        let members = [
            member(&b, Decision::Read),
            member(&ag, Decision::Read),
            member(&a, Decision::Read),
            member(&bg, Decision::Read),
        ];
        let mut backend = CaptureBackend::new(vec![
            pod_complete(),
            pod(vec![pod_identity()]),
            guitar(guitar_sweep(false)),
        ]);
        let events = RefCell::new(Vec::new());
        let opened = RefCell::new(Vec::new());
        let outcome = group::run(
            &mut Downloads::default(),
            &snapshot,
            &members,
            |key| current.borrow().contains(key),
            |key| {
                let mut opened = opened.borrow_mut();
                opened.push(key.clone());
                Some(opened.len())
            },
            |downloads, member| {
                if member.binding.key == ag {
                    let bound = admission::bind(&snapshot, &member.binding).unwrap();
                    let result = admission::acquire(
                        &bound,
                        |key| current.borrow().contains(key),
                        || Some(30),
                        || Ok(()),
                        |before| {
                            fake_checked_open(
                                before,
                                &events,
                                || {
                                    let mut now = current.borrow_mut();
                                    now.remove(&ag);
                                    now.insert(replacement.clone());
                                },
                                true,
                            )
                        },
                    );
                    return Execution {
                        result: result
                            .and_then(|()| panic!("stale guitar must not run downloader")),
                        interrupted: false,
                    };
                }
                execute(downloads, member, &mut backend, Mode::Normal)
            },
        )
        .unwrap();
        assert_eq!(outcome.first_opened, Some(1));
        assert!(
            matches!(&outcome.items[0], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        assert!(
            matches!(&outcome.items[1], Item::Executed(e) if e.result.as_ref().err().unwrap().resource_state() == ResourceState::RequiresVerification)
        );
        assert!(matches!(&outcome.items[2], Item::Blocked));
        assert!(
            matches!(&outcome.items[3], Item::Executed(e) if e.result.as_ref().unwrap().capture.is_some())
        );
        assert_eq!(*events.borrow(), ["open", "release"]);
        assert_eq!(*opened.borrow(), vec![b.clone(), ag, bg]);
        backend.assert_finished(3);
    }
}
