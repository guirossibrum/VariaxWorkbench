use variax_workbench::document::EditorDocument;

#[test]
fn undo_groups_failed_edits_and_atomic_saves_preserve_original() {
    let temporary = tempfile::tempdir().unwrap();
    let original = temporary.path().join("original.vwm");
    let bytes = include_bytes!("../fixtures/editor-preset.vwm");
    std::fs::write(&original, bytes).unwrap();
    let mut document = EditorDocument::open(&original).unwrap();
    assert!(!document.is_dirty());
    document.apply(|p| p.rename("First")).unwrap();
    let failed = document.apply(|p| {
        p.rename("Partial")?;
        Err("validation failed".into())
    });
    assert!(failed.is_err());
    assert_eq!(document.preset().name(), "First");
    document.undo();
    assert_eq!(document.preset().name(), "Synthetic");
    assert!(document.can_redo());
    document.begin_gesture();
    for name in ["Drag 1", "Drag 2", "Drag 3"] {
        document.apply(|p| p.rename(name)).unwrap();
    }
    document.end_gesture();
    document.undo();
    assert_eq!(document.preset().name(), "Synthetic");
    document.redo();
    assert_eq!(document.preset().name(), "Drag 3");
    let copy = temporary.path().join("copy.vwm");
    document.save_copy(&copy).unwrap();
    assert!(!document.is_dirty());
    assert_eq!(
        EditorDocument::open(&copy).unwrap().preset().name(),
        "Drag 3"
    );
    document.apply(|p| p.rename("Later")).unwrap();
    let saved = std::fs::read(&copy).unwrap();
    assert!(document.save_copy(&copy).is_err());
    assert_eq!(std::fs::read(&copy).unwrap(), saved);
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
    document.undo();
    assert!(!document.is_dirty());
}

#[test]
fn current_patch_clipboard_and_swap_preserve_destination_metadata() {
    use variax_workbench::{
        document::{CurrentPatchAction, CurrentPatchBuffers},
        preset::{PresetFile, PresetText},
    };

    let mut a = PresetFile::default_legacy_model_with_author("Source author").unwrap();
    a.rename("Source model").unwrap();
    a.set_parameter(0x02010001, 0x200000, 1, 2.0f32.to_bits())
        .unwrap();
    let mut b = PresetFile::default_legacy_model_with_author("Target author").unwrap();
    b.rename("Target model").unwrap();
    let mut a_doc = EditorDocument::from_preset(a, "source.vwm".into());
    let mut b_doc = EditorDocument::from_preset(b, "target.vwm".into());
    let mut buffers = CurrentPatchBuffers::default();
    use CurrentPatchAction::{Copy, Paste, PasteSwap, Swap};

    assert!(buffers.apply(&mut a_doc, Copy).unwrap());
    assert!(!a_doc.is_dirty());
    assert!(buffers.apply(&mut b_doc, Swap).unwrap());
    assert!(!b_doc.is_dirty());
    assert!(buffers.apply(&mut b_doc, Paste).unwrap());
    assert_eq!(b_doc.preset().name(), "Target model");
    assert_eq!(
        b_doc.preset().metadata(PresetText::Author).unwrap(),
        "Target author"
    );
    assert_eq!(
        b_doc.preset().parameter(0x02010001, 0x200000).unwrap().bits,
        2.0f32.to_bits()
    );
    assert!(buffers.apply(&mut b_doc, PasteSwap).unwrap());
    assert!(!b_doc.is_dirty());
    assert_eq!(b_doc.source, std::path::Path::new("target.vwm"));
}
