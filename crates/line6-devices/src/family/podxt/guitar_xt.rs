//! Shared Line 6 Edit Guitar XT exchanges (#484). Native attachment and
//! firmware admission are separate from the static protocol profile.

use super::procedures::request_editor_tone;
use super::profile::{SHARC_PROFILES, SharcModelGroup, SharcProfile};
use super::{BankKind, EditBuffer, Location, Packs, PodxtRequest, query_packs_checked};
use crate::{
    identity::Identity,
    session::{Link, Session},
};
use std::time::Duration;

/// The Guitar XT member of an already verified, exclusively held attachment.
#[derive(Clone, Copy, Debug)]
pub struct GuitarXtMember(&'static SharcProfile);

impl GuitarXtMember {
    /// Check Workbench's exact firmware admission as well as the product
    /// fields. The caller supplies the identity of this session's attachment.
    pub fn from_verified_identity(identity: &Identity) -> Option<Self> {
        let member = Self::from_identity(identity)?;
        member
            .0
            .matches_verified_identity(identity)
            .then_some(member)
    }

    fn from_identity(identity: &Identity) -> Option<Self> {
        SHARC_PROFILES
            .iter()
            .find(|profile| {
                profile.group == SharcModelGroup::GuitarXt && profile.matches_identity(identity)
            })
            .map(Self)
    }

    /// Request the current dump using this attachment's expected member.
    pub fn read_current<L: Link>(self, session: &mut Session<L>) -> Result<EditBuffer, String> {
        request_editor_tone(session, self.0, None)
    }

    /// Request one stored dump without changing the playing channel.
    pub fn read_stored<L: Link>(
        self,
        session: &mut Session<L>,
        bank: BankKind,
        index: u16,
    ) -> Result<EditBuffer, String> {
        request_editor_tone(session, self.0, Some(self.location(bank, index)?))
    }

    /// L6SharcTonePatchManager.ChangeDeviceProgram selects only tones.
    /// All three Guitar XT profiles use zero-based Program Change.
    pub fn select_program<L: Link>(
        self,
        session: &mut Session<L>,
        index: u16,
    ) -> Result<(), String> {
        session.send(PodxtRequest::Program(
            self.location(BankKind::Tones, index)?,
        ))
    }

    /// L6PODxtDevice.UpdateInstalledPacks uses the shared nine-byte reply.
    /// The mask is at byte 7. The reply layout has no verified member field.
    pub fn query_packs<L: Link>(self, session: &mut Session<L>) -> Result<Packs, String> {
        query_packs_checked(session, Duration::from_secs(1), || Ok(()))
    }

    fn location(self, bank: BankKind, index: u16) -> Result<Location, String> {
        Location::for_profile(self.0, bank, index).ok_or_else(|| {
            format!(
                "{} index {index} is outside the {} bank.",
                self.0.name,
                bank.name()
            )
        })
    }
}

#[cfg(test)]
mod tests;
