//! Shared Line 6 Edit Guitar XT exchanges (#484–#485). Native attachment and
//! firmware admission are separate from the static protocol profile.

use super::procedures::request_editor_tone;
use super::profile::{SHARC_PROFILES, SharcLayout, SharcModelGroup, SharcProfile};
use super::store::store_member_block;
use super::transfer::send_member_patch;
use super::{
    BankKind, EditBuffer, Location, Packs, PodxtRequest, TonePayload, query_packs_checked,
};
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

    /// L6SharcTonePatchManager.SendDeviceEditBuffer sends the current patch
    /// as a single 03 74 frame. Desktop and Pro native admission is pending.
    pub fn send_patch<L: Link>(
        self,
        session: &mut Session<L>,
        tone: &EditBuffer,
        stopping: impl Fn() -> bool,
    ) -> Result<(), String> {
        let tone = self.write_payload(tone)?;
        check_write_stop(&stopping)?;
        send_member_patch(session, self.0.tone_member, &tone)
    }

    /// Stage a confirmed desktop or Pro block, then send 03 72 and wait for
    /// a receipt. The caller holds the verified attachment and store approval.
    /// Cancellation before commit leaves any frames already sent uncommitted.
    /// A failed commit write or receipt leaves the slot state unknown.
    pub fn store_patches<L: Link>(
        self,
        session: &mut Session<L>,
        patches: &[(Location, &EditBuffer)],
        stopping: impl Fn() -> bool,
    ) -> Result<(), String> {
        check_write_stop(&stopping)?;
        let staged = patches
            .iter()
            .map(|&(location, tone)| {
                let slot = self.location(location.kind(), location.index())?;
                Ok((slot, self.write_payload(tone)?))
            })
            .collect::<Result<Vec<_>, String>>()?;
        store_member_block(session, self.0, &staged, || check_write_stop(&stopping))
    }

    fn write_payload(self, dump: &EditBuffer) -> Result<TonePayload, String> {
        if self.0.layout == SharcLayout::Live {
            return Err("PODxt Live uses its dedicated editor write paths.".into());
        }
        let payload = TonePayload::from_member_dump(self.0, dump)?;
        // L6SharcToneEditor exposes these linked fields only in the Live panel.
        if (96..=101)
            .chain(120..=127)
            .any(|cc| payload.as_bytes()[32 + cc] != 0)
        {
            return Err(format!(
                "{} does not support Live linked Variax fields.",
                self.0.name
            ));
        }
        Ok(payload)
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

fn check_write_stop(stopping: &impl Fn() -> bool) -> Result<(), String> {
    if stopping() {
        return Err("The Guitar XT write was cancelled.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
