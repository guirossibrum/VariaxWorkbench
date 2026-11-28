use crate::editor::{detection::DeviceKey, tabs::DeviceTab};

#[derive(Clone)]
pub(super) struct Attachment {
    pub(super) key: DeviceKey,
    pub(super) path: String,
    pub(super) address: u8,
    #[cfg(any(test, target_os = "linux", target_os = "macos"))]
    pub(super) companion:
        Option<std::sync::Arc<crate::editor::detection::variax_companion::Dispatch>>,
}

impl Attachment {
    pub(super) fn current_for_companion(&self) -> bool {
        #[cfg(any(test, target_os = "linux", target_os = "macos"))]
        if let Some(companion) = &self.companion {
            return companion.is_current(&self.key);
        }
        true
    }

    pub(super) fn verified(device: &DeviceTab) -> Option<Self> {
        let (path, address) = device.verified_attachment()?;
        Some(Self {
            key: device.device.key.clone(),
            path: path.into(),
            address,
            #[cfg(any(test, target_os = "linux", target_os = "macos"))]
            companion: device.device.variax_companion.clone(),
        })
    }
}

impl PartialEq for Attachment {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Attachment {}
