//! Attachment identity shared by device transports and desktop discovery.

#[cfg(any(test, windows))]
pub(crate) const WINUSB_TOKEN_TAG: u64 = 1 << 63;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AttachmentKey {
    pub path: String,
    pub address: Option<u8>,
    pub generation: u64,
    pub registry_id: Option<u64>,
    pub standalone_variax: bool,
}

impl AttachmentKey {
    pub fn usb_location(&self) -> Option<(&str, u8)> {
        Some((&self.path, self.address?))
    }

    pub fn is_macos_attachment(&self) -> bool {
        #[cfg(windows)]
        return self
            .registry_id
            .is_some_and(|token| token & WINUSB_TOKEN_TAG == 0);
        #[cfg(not(windows))]
        self.registry_id.is_some()
    }

    /// Registry generation of an observed macOS attachment.
    pub fn usb_registry_id(&self) -> Option<u64> {
        self.registry_id.filter(|_| self.is_macos_attachment())
    }

    /// Native attachment token: a macOS registry entry or a WinUSB epoch.
    pub fn usb_attachment_token(&self) -> Option<u64> {
        self.registry_id
    }
}
