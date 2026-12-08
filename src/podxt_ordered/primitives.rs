//! Shared primitives for the ordered PODxt transport lifecycle.

use crate::attachment_key::AttachmentKey;
use std::sync::{Arc, mpsc};

/// A submitted retained exchange. Dropping this handle does not cancel work.
pub struct RetainedCompletion<T>(mpsc::Receiver<Option<Result<T, String>>>);

impl<T> RetainedCompletion<T> {
    pub fn from_receiver(receive: mpsc::Receiver<Option<Result<T, String>>>) -> Self {
        Self(receive)
    }

    #[cfg(test)]
    pub fn for_test() -> (Self, mpsc::Sender<Option<Result<T, String>>>) {
        let (send, receive) = mpsc::channel();
        (Self(receive), send)
    }

    pub fn try_result(&self) -> Result<Option<Result<T, String>>, mpsc::TryRecvError> {
        self.0.try_recv()
    }
}

#[derive(Clone, Debug)]
pub struct ChannelGeneration {
    attachment: AttachmentKey,
    generation: u64,
    owner: Arc<()>,
}

impl PartialEq for ChannelGeneration {
    fn eq(&self, other: &Self) -> bool {
        self.attachment == other.attachment
            && self.generation == other.generation
            && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for ChannelGeneration {}

impl ChannelGeneration {
    pub fn new(attachment: AttachmentKey, generation: u64, owner: Arc<()>) -> Self {
        Self {
            attachment,
            generation,
            owner,
        }
    }

    pub fn is_attachment(&self, attachment: &AttachmentKey) -> bool {
        self.attachment == *attachment
    }

    pub fn matches(&self, attachment: &AttachmentKey, generation: u64, owner: &Arc<()>) -> bool {
        self.is_attachment(attachment)
            && self.generation == generation
            && Arc::ptr_eq(&self.owner, owner)
    }

    #[cfg(test)]
    pub fn for_test(attachment: AttachmentKey, generation: u64) -> Self {
        Self::new(attachment, generation, Arc::new(()))
    }
}

pub enum AfterExchange<T> {
    Retain(T),
    RetainLibrary(T),
    RecallSent(T, u8),
    Release(T),
}
