//! Checked handoff between the two claimed direct USB interfaces.

use super::{Procedure, Route, RouteClass, Stage, boundary, diagnostics, observe_boundary};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::rig_check) enum Interface {
    Podxt,
    Variax,
}

impl Interface {
    fn number(self) -> u8 {
        match self {
            Self::Podxt => 0,
            Self::Variax => 1,
        }
    }
}

/// Keep only one live handle. A release error leaves interface ownership
/// uncertain, so the rest of this run cannot reopen either interface.
pub(in crate::rig_check) struct DirectUsb<L> {
    active: Option<(Interface, L)>,
    release_error: Option<String>,
}

impl<L> Default for DirectUsb<L> {
    fn default() -> Self {
        Self {
            active: None,
            release_error: None,
        }
    }
}

impl<L> DirectUsb<L> {
    pub(in crate::rig_check) fn active(&self) -> Option<Interface> {
        self.active.as_ref().map(|(side, _)| *side)
    }

    pub(in crate::rig_check) fn release_failed(&self) -> bool {
        self.release_error.is_some()
    }

    pub(in crate::rig_check) fn link(
        &mut self,
        side: Interface,
        open: impl FnOnce() -> Result<L, String>,
        finish: impl FnOnce(&mut L) -> Result<(), String>,
    ) -> Result<&mut L, String> {
        let active = self.active();
        if active != Some(side) {
            if active == Some(Interface::Variax) {
                // Switching to the PODxt also gives the guitar interface back.
                boundary(Procedure::Release, Route::DirectUsb, Stage::Release, || {
                    self.release(finish)
                })?;
            } else {
                self.release(finish)?;
            }
            self.active = Some((side, open()?));
        }
        Ok(&mut self.active.as_mut().expect("link opened").1)
    }

    pub(in crate::rig_check) fn release(
        &mut self,
        finish: impl FnOnce(&mut L) -> Result<(), String>,
    ) -> Result<Vec<String>, String> {
        if let Some(error) = &self.release_error {
            return Err(error.clone());
        }
        let Some((side, mut link)) = self.active.take() else {
            return Ok(Vec::new());
        };
        let number = side.number();
        let result = match side {
            Interface::Podxt => diagnostics::podxt(Procedure::Release, Route::DirectUsb, || {
                observe_boundary(RouteClass::Unspecified, Stage::Release, || {
                    finish(&mut link)
                })
            }),
            Interface::Variax => finish(&mut link),
        };
        if let Err(error) = result {
            let error = format!("PODxt Live interface {number} release failed: {error}");
            self.release_error = Some(error.clone());
            return Err(error);
        }
        Ok(vec![format!("PODxt Live interface {number} released.")])
    }
}
