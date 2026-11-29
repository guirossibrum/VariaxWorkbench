use super::*;

fn distinguishable_tones() -> (TonePayload, TonePayload) {
    let working = tone();
    let mut saved = *working.as_bytes();
    saved[..16].fill(b' ');
    saved[..10].copy_from_slice(b"Saved Tone");
    saved[32 + 13] = 29;
    (working, TonePayload::from_bytes(saved).unwrap())
}

#[test]
fn working_and_addressed_reads_are_distinct() {
    let (working, saved) = distinguishable_tones();
    let slot = Location::new(BankKind::Tones, 64).unwrap();
    let mut quiet = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(
            Path::PodxtMidi,
            vec![
                (
                    vec![0xf0, 0, 1, 0x0c, 3, 0x75, 0xf7],
                    vec![working.edit_dump().raw],
                ),
                (
                    vec![0xf0, 0, 1, 0x0c, 3, 0x73, 1, 64, 0, 0, 0xf7],
                    vec![saved.edit_dump().raw],
                ),
            ],
        ),
        &AllowAll,
        &mut quiet,
    );
    let mut outstanding = false;
    let playing = read_verified_current_tone(
        &mut session,
        || Ok(()),
        None,
        &mut outstanding,
        |_, _, _| Ok(ToneReadEvent::Unexpected),
    )
    .unwrap();
    assert!(!outstanding);
    assert_eq!(TonePayload::from_dump(&playing).unwrap(), working);
    let stored = read_stored_tone(&mut session, slot).unwrap();
    assert_eq!(TonePayload::from_dump(&stored.unwrap()).unwrap(), saved);
    session.link.assert_finished();
}

#[test]
fn checked_get_returns_the_working_tone_with_channel_and_pack_probes() {
    let (expected, _, script) = whole_tone_preflight();
    let (working, _) = distinguishable_tones();
    let mut script = script[..4].to_vec();
    script.push(channel_reply());
    let mut quiet = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, script),
        &AllowAll,
        &mut quiet,
    );
    let mut outstanding = false;
    let actual =
        get_editor_buffer_tracking_reply(&mut session, || false, &mut outstanding).unwrap();
    assert!(!outstanding);
    assert_eq!(actual.channel, expected.channel);
    assert_eq!(actual.packs, expected.packs);
    assert_eq!(TonePayload::from_dump(&actual.tone).unwrap(), working);
    session.link.assert_finished();
}

#[test]
fn checked_resend_verifies_the_distinct_saved_slot_and_sends_the_working_tone() {
    let (working, saved) = distinguishable_tones();
    let (expected, mut backup, mut script) = whole_tone_preflight();
    backup.original = saved.clone();
    script.last_mut().unwrap().1 = vec![saved.edit_dump().raw];
    let original_send = events("edit", "out ").remove(0);
    assert_eq!(original_send, working.edit_dump().raw);
    script.extend([
        channel_reply(),
        (original_send, Vec::new()),
        reply(PodxtRequest::EditBuffer, working.edit_dump().raw),
        channel_reply(),
        reply(PodxtRequest::Stored(backup.slot), saved.edit_dump().raw),
    ]);
    let mut quiet = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, script),
        &AllowAll,
        &mut quiet,
    );

    let actual = send_whole_tone(
        &mut session,
        &expected,
        WholeToneSource::Current,
        &backup,
        || false,
    )
    .unwrap();
    assert_eq!(TonePayload::from_dump(&actual.tone).unwrap(), working);
    let stored = read_stored_tone(&mut session, backup.slot).unwrap();
    assert_eq!(TonePayload::from_dump(&stored.unwrap()).unwrap(), saved);
    session.link.assert_finished();
}

#[test]
fn editor_read_and_send_use_only_the_original_edit_buffer_messages() {
    let (working, saved) = distinguishable_tones();
    let sent = events("edit", "out ").remove(0);
    let slot = Location::new(BankKind::Tones, 64).unwrap();
    for send in [false, true] {
        let mut script = vec![(
            vec![0xf0, 0, 1, 0x0c, 3, 0x75, 0xf7],
            vec![working.edit_dump().raw],
        )];
        if send {
            script.push((sent.clone(), vec![]));
        }
        // This addressed read is the test's final assertion, not part of either action.
        script.push(reply(PodxtRequest::Stored(slot), saved.edit_dump().raw));
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script),
            &AllowAll,
            &mut quiet,
        );
        let mut outstanding = false;
        let observed = request_editor_patch(&mut session, || false, &mut outstanding).unwrap();
        assert_eq!(observed, working);
        assert!(!outstanding);
        if send {
            send_editor_patch(&mut session, &observed).unwrap();
        }
        assert_eq!(
            TonePayload::from_dump(&read_stored_tone(&mut session, slot).unwrap().unwrap())
                .unwrap(),
            saved,
        );
        session.link.assert_finished();
    }
}

#[test]
fn unanswered_editor_request_stops_after_three_one_second_windows() {
    let mut quiet = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(
            Path::PodxtMidi,
            vec![(vec![0xf0, 0, 1, 0x0c, 3, 0x75, 0xf7], vec![]); 3],
        ),
        &AllowAll,
        &mut quiet,
    );
    let mut outstanding = false;
    assert!(request_editor_patch(&mut session, || false, &mut outstanding).is_err());
    assert!(outstanding);
    assert_eq!(session.link.elapsed(), Duration::from_millis(3_600));
    assert!(request_editor_patch(&mut session, || false, &mut outstanding).is_err());
    session.link.assert_finished();
}
