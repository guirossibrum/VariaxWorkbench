//! Shared admission and file conversion for connected-editor reads.
use std::time::Duration;

pub const VARIAX_RETRY_DELAY: Duration = Duration::from_millis(750);
pub const VARIAX_DOWNLOAD_INCOMPLETE: &str = "Guitar download did not finish. Your library and open document were kept. Choose Download from guitar… to try again.";

pub fn variax_restore_notice(restore: &line6_devices::family::variax::Restore) -> String {
    use line6_devices::family::variax::Restore;
    match restore {
        Restore::Switched { to, verified } => {
            let preset = format!("{} {}", to.bank_name(), to.slot() + 1);
            if *verified {
                format!("Reselected and verified {preset}.")
            } else {
                format!("Reselected {preset}, but read-back did not verify it.")
            }
        }
        Restore::NoUniqueMatch { matches } => format!(
            "Found {matches} matches for the original guitar preset. No preset was reselected."
        ),
        Restore::Failed(error) => format!("Could not restore the original guitar preset: {error}"),
    }
}
