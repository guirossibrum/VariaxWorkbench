use super::*;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Arrival {
    Current,
    Cancelled,
    StaleAttempt,
    ReplacedAttachment,
    Disconnected,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Read {
    Verified,
    MissingPreset,
    MissingFinalBankName,
    MismatchedReturn,
    AmbiguousReturn,
    BridgeReleaseFailed,
    UsbReleaseFailed,
    PartialWithBothReleaseFailures,
}

impl Read {
    fn cleanup(self) -> Option<&'static str> {
        match self {
            Self::MismatchedReturn => Some("did not verify"),
            Self::AmbiguousReturn => Some("Found 2 matches"),
            Self::BridgeReleaseFailed => Some("Bridge release failed"),
            Self::UsbReleaseFailed | Self::PartialWithBothReleaseFailures => {
                Some("USB release failed")
            }
            _ => None,
        }
    }

    fn replay(self, attachment: &Attachment) -> ReadResult {
        use variax::backup::RefreshError;

        let mut capture =
            complete_capture(attachment, &AtomicBool::new(false), &AtomicUsize::new(0))?;
        let mut received = EditorDocument::from_bundle(capture.bundle, PathBuf::new())?;
        received.apply(|preset| preset.rename("Incoming fixture"))?;
        capture.bundle = BundleFile::parse(received.as_bytes().to_vec())?;
        let to = variax::Preset::new(3, 2).unwrap();
        let verified_return = Restore::Switched { to, verified: true };
        match self {
            Self::Verified => {}
            Self::MissingPreset
            | Self::MissingFinalBankName
            | Self::PartialWithBothReleaseFailures => {
                let (reason, release_error, usb) = match self {
                    Self::MissingPreset => ("Missing preset reply", None, None),
                    Self::MissingFinalBankName => ("Missing final bank name", None, None),
                    Self::PartialWithBothReleaseFailures => (
                        "Missing preset reply",
                        Some("Bridge release failed.".into()),
                        Some("USB release failed.".into()),
                    ),
                    _ => unreachable!(),
                };
                return Err(read_failure(
                    RefreshError::Incomplete {
                        reason: reason.into(),
                        restore: verified_return,
                        release_error,
                    },
                    usb,
                ));
            }
            Self::MismatchedReturn => {
                capture.playback = CapturePlayback::CheckedReturn(Restore::Switched {
                    to,
                    verified: false,
                });
            }
            Self::AmbiguousReturn => {
                capture.playback =
                    CapturePlayback::CheckedReturn(Restore::NoUniqueMatch { matches: 2 });
            }
            Self::BridgeReleaseFailed => {
                capture.release_error = Some("Bridge release failed.".into())
            }
            Self::UsbReleaseFailed => capture.release_error = Some("USB release failed.".into()),
        }
        Ok(capture)
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct Case {
    read: Read,
    arrival: Arrival,
    prior: bool,
}

impl Case {
    fn assert_outcome(self) {
        let (ctx, mut app) = app();
        let editor = app.variax_mut();
        let mut rig = verified_rig();
        let tab = verified_tab_for(&mut rig);
        editor.observe_device(Some(&tab));
        allow_fake_automatic_download(editor);
        assert!(matches!(
            editor.connection_sync_admission(false),
            SyncAdmission::Consent(_)
        ));
        assert!(matches!(
            editor.connection_sync_admission(true),
            SyncAdmission::Ready(count) if count.get() == 60
        ));
        let original = editor.refresh.attachment.clone().unwrap();

        let make_attempt = |id| Attempt {
            id,
            attachment: original.key.clone(),
            trace: diagnostics::begin(),
            route: original.diagnostic_route(),
        };
        if self.prior {
            let attempt = make_attempt(1);
            editor.refresh.active = Some(attempt.clone());
            let previous =
                complete_capture(&original, &AtomicBool::new(false), &AtomicUsize::new(0));
            editor
                .finish_refresh(
                    attempt,
                    false,
                    Some(DocumentView::capture(editor)),
                    previous,
                )
                .unwrap();
        }
        editor.change(|preset| preset.rename("Keep this draft"));
        let view = DocumentView::capture(editor);
        let retained = editor.refresh.latest_download.as_ref().map(|download| {
            (
                download.captured_at,
                download.attachment.clone(),
                download.bundle.as_bytes().to_vec(),
            )
        });

        let mut active = make_attempt(2);
        let arrival = self.arrival;
        let incoming = match arrival {
            Arrival::StaleAttempt => make_attempt(1),
            Arrival::ReplacedAttachment => {
                rig.report_guitar_disconnect(
                    &tab.device.key,
                    crate::editor::registry::DEVICE_PROFILES,
                )
                .unwrap();
                assert!(rig.queue_guitar_refresh(&tab.device.key.attachment, false));
                let replacement = verified_tab_for(&mut rig);
                assert_ne!(replacement.device.key, original.key);
                assert_eq!(replacement.device.key.attachment, original.key.attachment);
                editor.observe_device(Some(&replacement));
                active.attachment = replacement.device.key;
                make_attempt(2)
            }
            Arrival::Disconnected => {
                editor.follow.queue_disconnect(&ctx);
                editor.observe_follow(&ctx);
                assert!(editor.follow.disconnected());
                active.clone()
            }
            Arrival::Current | Arrival::Cancelled => active.clone(),
        };
        editor.refresh.active = Some(active.clone());
        assert_eq!(
            editor.refresh.accepts(&incoming),
            !matches!(arrival, Arrival::StaleAttempt | Arrival::ReplacedAttachment)
        );
        let capture = self.read.replay(&original);
        let incoming_bytes = capture
            .as_ref()
            .ok()
            .map(|capture| capture.bundle.as_bytes().to_vec());
        let result = editor.finish_refresh(
            incoming,
            arrival == Arrival::Cancelled,
            Some(DocumentView::capture(editor)),
            capture,
        );

        if arrival == Arrival::Current && self.read == Read::Verified {
            result.unwrap();
            let download = editor.refresh.latest_download.as_ref().unwrap();
            assert_eq!(download.attachment, original.key);
            assert_eq!(download.position, Some((3, 2)));
            assert_eq!(download.bundle.as_bytes(), incoming_bytes.unwrap());
            assert_eq!(editor.document.as_ref().unwrap().selection(), Some((3, 2)));
            assert!(matches!(
                editor.connection_sync_admission(true),
                SyncAdmission::Complete
            ));
            assert!(editor.take_refresh_warning().is_none());
            assert!(editor.refresh.active.is_none());
            return;
        }

        let failure = result.expect_err("ineligible completion published");
        if arrival == Arrival::Disconnected {
            assert!(failure.message.contains("disconnected"), "{failure:?}");
        }
        if arrival == Arrival::Current {
            let reason = match self.read {
                Read::MissingPreset => "Missing preset reply",
                Read::MissingFinalBankName => "Missing final bank name",
                _ => self.read.cleanup().unwrap(),
            };
            assert!(failure.message.contains(reason), "{failure:?}");
        }
        if matches!(
            arrival,
            Arrival::Current | Arrival::Cancelled | Arrival::Disconnected
        ) && failure.retry.is_none()
        {
            assert_eq!(
                editor.status,
                variax_workbench::editor_download::VARIAX_DOWNLOAD_INCOMPLETE
            );
        }
        assert!(view.still_open(editor));
        let doc = editor.document.as_ref().unwrap();
        assert!(doc.is_dirty() && doc.can_undo());
        assert_eq!(
            editor.refresh.latest_download.as_ref().map(|download| (
                download.captured_at,
                download.attachment.clone(),
                download.bundle.as_bytes().to_vec(),
            )),
            retained
        );
        if matches!(arrival, Arrival::StaleAttempt | Arrival::ReplacedAttachment) {
            assert!(editor.refresh.accepts(&active));
        } else {
            assert!(editor.refresh.active.is_none());
        }
        match (self.read.cleanup(), arrival, editor.take_refresh_warning()) {
            (
                Some(reason),
                arrival,
                Some(DeviceEvent::GuitarCleanupWarning {
                    attachment,
                    message,
                }),
            ) if arrival != Arrival::Current => {
                assert_eq!(attachment, original.key);
                assert!(message.contains(reason), "{message}");
                if self.read == Read::PartialWithBothReleaseFailures {
                    assert!(message.contains("Bridge release failed"), "{message}");
                }
            }
            (None, _, None) | (Some(_), Arrival::Current, None) => {}
            _ => panic!("unexpected cleanup warning"),
        }
        if self.read.cleanup().is_some() {
            assert_eq!(
                editor.refresh.blocked_automatic_route.as_ref(),
                Some(&original.key)
            );
            if !self.prior && arrival == Arrival::Current {
                assert!(matches!(
                    editor.connection_sync_admission(true),
                    SyncAdmission::Blocked(_)
                ));
            }
        } else {
            assert!(editor.refresh.blocked_automatic_route.is_none());
        }
    }
}

#[test]
fn checked_sweep_completion_matrix() {
    let start = std::time::Instant::now();
    let mut seen = std::collections::HashSet::new();
    let mut published = 0;
    for prior in [false, true] {
        for arrival in [
            Arrival::Current,
            Arrival::Cancelled,
            Arrival::StaleAttempt,
            Arrival::ReplacedAttachment,
            Arrival::Disconnected,
        ] {
            for read in [
                Read::Verified,
                Read::MissingPreset,
                Read::MissingFinalBankName,
                Read::MismatchedReturn,
                Read::AmbiguousReturn,
                Read::BridgeReleaseFailed,
                Read::UsbReleaseFailed,
                Read::PartialWithBothReleaseFailures,
            ] {
                let case = Case {
                    read,
                    arrival,
                    prior,
                };
                assert!(seen.insert(case), "duplicate {case:?}");
                if let Err(failure) = std::panic::catch_unwind(|| case.assert_outcome()) {
                    eprintln!("checked sweep completion {case:?}");
                    std::panic::resume_unwind(failure);
                }
                published += usize::from(arrival == Arrival::Current && read == Read::Verified);
            }
        }
    }
    assert_eq!((seen.len(), published, seen.len() - published), (80, 2, 78));
    eprintln!(
        "checked sweep completion: {published} published and {} rejected in {:?}",
        seen.len() - published,
        start.elapsed()
    );
}
