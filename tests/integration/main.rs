#[path = "../common/mod.rs"]
mod common;
#[path = "../common/vwm_mutations.rs"]
mod vwm_mutations;

// The CLI harness needs its original crate-root module path.
#[path = "../../src/cli/mod.rs"]
mod cli;

mod audio_inventory;
mod bank_document;
mod cli_broken_pipe;
mod cli_device_platform;
mod cli_diagnostics;
mod cli_json;
mod cli_shell;
mod document;
mod edit_domains;
mod editor_file_original;
mod editor_session_cli;
mod firmware_inspect;
mod gui_cli_parity;
mod hd500x_cli;
mod host_render;
mod malformed;
mod manual_check;
mod offline_cli;
mod podxt_edit_buffer_parity;
mod podxt_file_compatibility;
mod podxt_offline_cli;
mod randomized_math_profiles;
mod recording_cli;
mod scripts_index;
mod session_log_isolation;
mod status_ledger_merge;
mod switch_state;
mod test_device_boundary;
mod variax_handbook_reference;
mod variax_offline_cli;
mod vwm_file_coverage;
mod workbench_hd_cli;
mod workbench_hd_files_cli;
mod workbench_hd_startup_cli;
