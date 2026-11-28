use super::Inventory;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Epoch(AtomicU64);

impl Default for Epoch {
    fn default() -> Self {
        Self(AtomicU64::new(1))
    }
}

impl Epoch {
    pub(super) fn changed(&self) {
        // Saturation is permanent and fails closed without reusing an old ID.
        let _ = self
            .0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |previous| {
                previous.checked_add(1)
            });
    }

    pub(super) fn current(&self) -> Result<u64, String> {
        let value = self.0.load(Ordering::Acquire);
        if value == u64::MAX {
            return Err("WinMM topology generation exhausted".into());
        }
        Ok(value)
    }

    pub(super) fn stable_scan(
        &self,
        mut inventory: impl FnMut() -> Result<Inventory, String>,
    ) -> Result<(u64, Inventory), String> {
        let epoch = self.current()?;
        let first = inventory()?;
        let second = inventory()?;
        if first != second || self.current()? != epoch {
            return Err("WinMM inventory changed during the scan".into());
        }
        Ok((epoch, second))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::winmm::Port;

    #[test]
    fn equal_scans_cannot_hide_notifications_in_the_scan_window() {
        let epoch = Epoch::default();
        let scan = || Ok(Inventory::default());
        assert_eq!(epoch.stable_scan(scan).unwrap().0, 1);
        let mut first = true;
        assert!(
            epoch
                .stable_scan(|| {
                    if first {
                        epoch.changed(); // removal
                        epoch.changed(); // return of an identical binding
                        first = false;
                    }
                    scan()
                })
                .is_err()
        );
        assert_eq!(epoch.stable_scan(scan).unwrap().0, 3);
    }

    #[test]
    fn differing_scans_fail_without_notification_and_epoch_never_wraps() {
        let epoch = Epoch(AtomicU64::new(u64::MAX - 1));
        let mut scan = Inventory::default();
        assert!(
            epoch
                .stable_scan(|| {
                    let result = scan.clone();
                    scan.inputs.push(Port {
                        id: 1,
                        binding: None,
                    });
                    Ok(result)
                })
                .is_err()
        );
        epoch.changed();
        epoch.changed();
        assert!(
            epoch
                .stable_scan(|| panic!("saturated epoch must refuse before enumeration"))
                .is_err()
        );
    }
}
