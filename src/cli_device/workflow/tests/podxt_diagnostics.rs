use super::*;
use podxt::{Global, PodxtRequest};

fn script(requests: impl IntoIterator<Item = (PodxtRequest, Option<Vec<u8>>)>) -> Vec<Exchange> {
    std::iter::once((
        PodxtRequest::Identity,
        Some(crate::identity_stage::bridge_reply()),
    ))
    .chain(requests)
    .map(|(request, response)| (request.bytes(), response))
    .collect()
}

#[test]
fn diagnostic_snapshots_use_verified_read_only_requests_and_publish_after_release() {
    let mut reports = std::collections::BTreeMap::new();
    for (kind, requests) in [
        (
            "tone",
            vec![(
                PodxtRequest::EditBuffer,
                Some(recall::tone(b"Snapshot", 82)),
            )],
        ),
        (
            "packs",
            vec![(
                PodxtRequest::InstalledPacks,
                Some(vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0, 4, 0xf7]),
            )],
        ),
        (
            "globals",
            Global::STATUS
                .into_iter()
                .map(|field| {
                    let reply = (field != Global::ClipStatus)
                        .then(|| vec![0xf0, 0, 1, 0x0c, 3, 0x57, field.id(), 1, 2, 3, 4, 0xf7]);
                    (PodxtRequest::QueryGlobal(field), reply)
                })
                .collect(),
        ),
    ] {
        let fake = Fake {
            pod_script: RefCell::new(Some(script(requests))),
            ..Fake::default()
        };
        let report = invoke(W::DevicePodxtDiagnostic, &[kind, "--yes"], &fake, fixture);
        assert!(report.error.is_none(), "{report:?}");
        reports.insert(kind, serde_json::to_value(&report).unwrap());
        assert_eq!(fake.closed.get(), 1);
        let row = &report.units[0];
        assert_eq!(row.state, State::Verified);
        match kind {
            "tone" => assert_eq!(row.tone.as_ref().unwrap().name, "Snapshot"),
            "packs" => assert!(
                matches!(row.diagnostic, Some(DiagnosticReport::Packs { mask: 4, ref names }) if names == &["FX Junkie"])
            ),
            "globals" => {
                let Some(DiagnosticReport::Globals { values }) = &row.diagnostic else {
                    panic!("{row:?}")
                };
                assert_eq!(values.len(), 21);
                assert_eq!(values[0], (Global::Version.name(), Some(0x1234)));
                assert_eq!(values[1], (Global::ClipStatus.name(), None));
            }
            _ => unreachable!(),
        }
    }
    let fixture = include_str!("../../../../tests/fixtures/cli-json/podxt-diagnostic-v1.json");
    let expected = if cfg!(target_os = "macos") {
        fixture.replace(
            "Linux ALSA raw MIDI via PODxt Live USB",
            "macOS USB interface 0",
        )
    } else {
        fixture.to_owned()
    };
    assert_eq!(reports, serde_json::from_str(&expected).unwrap());
}

#[test]
fn a_refusal_or_cancellation_keeps_diagnostic_results_private() {
    let fake = Fake::default();
    let report = invoke(W::DevicePodxtDiagnostic, &["packs"], &fake, || {
        panic!("unexpected inventory")
    });
    assert!(report.units.is_empty());
    assert_eq!(report.status(), Status::Refused);

    let fake = Fake {
        pod_script: RefCell::new(Some(script([(PodxtRequest::InstalledPacks, None)]))),
        ..Fake::default()
    };
    let report = invoke(
        W::DevicePodxtDiagnostic,
        &["packs", "--yes"],
        &fake,
        fixture,
    );
    assert_eq!(report.status(), Status::Incomplete);
    assert!(report.units[0].diagnostic.is_none());
    assert_eq!(fake.closed.get(), 1);

    let fake = Fake {
        pod_script: RefCell::new(Some(script([]))),
        cancel_on: Some(PodxtRequest::Identity.bytes()),
        ..Fake::default()
    };
    let report = invoke(W::DevicePodxtDiagnostic, &["tone", "--yes"], &fake, fixture);
    assert_eq!(report.status(), Status::Cancelled);
    assert!(report.units[0].tone.is_none());
    assert_eq!(fake.closed.get(), 1);

    let fake = Fake {
        pod_script: RefCell::new(Some(script([(
            PodxtRequest::EditBuffer,
            Some(recall::tone(b"Private", 20)),
        )]))),
        release_fails: Some(ProductProfile::PodxtLive),
        ..Fake::default()
    };
    let report = invoke(W::DevicePodxtDiagnostic, &["tone", "--yes"], &fake, fixture);
    assert_eq!(report.units[0].state, State::CleanupFailed);
    assert_eq!(report.status(), Status::Failed);
    assert!(report.units[0].tone.is_none());
    assert_eq!(fake.closed.get(), 1);
}
