const DOWNLOADS: &str = include_str!("../../src/cli_device/workflow/downloads.rs");

// The decoder is available even when the native editor operations are compiled out.
const _: fn(
    line6_devices::family::variax::PresetMetadata,
) -> Result<variax_workbench::preset::PresetFile, String> =
    variax_workbench::variax_device_sync::model_from_metadata;

#[test]
fn variax_edit_buffer_download_uses_the_route_capability_and_shared_decoder() {
    let (before_reader, reader) = DOWNLOADS.split_once("\nfn read_edit_buffer<").unwrap();
    assert!(
        !before_reader
            .trim_end()
            .lines()
            .last()
            .unwrap()
            .starts_with("#[cfg")
    );
    let (body, _) = reader.split_once("\n}").unwrap();
    assert!(body.contains("session.link.route_class().working_buffer_read()"));
    let decoder = "variax_device_sync::model_from_metadata";
    assert!(body.contains(decoder));
    assert_eq!(DOWNLOADS.matches(decoder).count(), 1);

    let dispatch = DOWNLOADS
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n");
    let (before_dispatch, _) = dispatch
        .split_once("Kind::EditBuffer | Kind::AdoptEditBuffer => {\nread_edit_buffer(")
        .unwrap();
    assert!(
        !before_dispatch
            .trim_end()
            .lines()
            .last()
            .unwrap()
            .starts_with("#[cfg")
    );
}
