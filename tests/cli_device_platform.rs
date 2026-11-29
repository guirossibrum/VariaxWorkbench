const DOWNLOADS: &str = include_str!("../src/cli_device/workflow/downloads.rs");
const DEVICE_SYNC: &str = include_str!("../src/families/variax/device_sync.rs");

#[test]
fn variax_edit_buffer_download_matches_the_decoder_cfg() {
    let (before_export, exports) = DEVICE_SYNC.split_once("pub use procedure::{").unwrap();
    assert!(exports.contains("model_from_metadata"));
    let decoder_cfg = before_export.trim_end().lines().last().unwrap();
    assert_eq!(
        decoder_cfg,
        "#[cfg(any(test, all(feature = \"usb\", target_os = \"linux\")))]"
    );

    let (_, function) = DOWNLOADS
        .split_once(&format!("{decoder_cfg}\nfn read_edit_buffer<"))
        .expect("the edit-buffer reader needs the decoder's cfg");
    let (body, _) = function.split_once("\n}").unwrap();
    let decoder = "variax_device_sync::model_from_metadata";
    assert!(body.contains(decoder));
    assert_eq!(DOWNLOADS.matches(decoder).count(), 1);

    let dispatch = DOWNLOADS
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(dispatch.contains(&format!(
        "{decoder_cfg}\nKind::EditBuffer | Kind::AdoptEditBuffer => {{\nread_edit_buffer("
    )));
    assert!(dispatch.contains(concat!(
        "#[cfg(not(any(test, all(feature = \"usb\", target_os = \"linux\"))))]\n",
        "Kind::EditBuffer | Kind::AdoptEditBuffer => {\n",
        "Err(Failure::refused(VARIAX_EDITOR_REQUIRES_LINUX))"
    )));
}
