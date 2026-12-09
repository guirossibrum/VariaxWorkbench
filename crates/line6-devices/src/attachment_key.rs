//! Attachment identity shared by device transports and desktop discovery.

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

    /// Registry generation of this observed macOS USB attachment.
    pub fn usb_registry_id(&self) -> Option<u64> {
        self.registry_id
    }
}
