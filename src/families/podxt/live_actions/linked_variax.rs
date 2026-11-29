//! Editor panel selection is independent of the tone's saved Variax family.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    Electric,
    Acoustic,
    Bass,
}

impl Panel {
    pub const ALL: [Self; 4] = [Self::None, Self::Electric, Self::Acoustic, Self::Bass];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|panel| panel.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Electric => "electric",
            Self::Acoustic => "acoustic",
            Self::Bass => "bass",
        }
    }

    // Line 6 Edit 3.06 L6SharcToneEditor.SetupBottomPanel.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "(no Variax)",
            Self::Electric => "Variax 300/500/700",
            Self::Acoustic => "Variax Acoustic",
            Self::Bass => "Variax Bass",
        }
    }

    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::None => &[],
            Self::Electric => &["VARIAX_FAMILY_0_MODEL", "VARIAX_FAMILY_0_PARAM1"],
            Self::Acoustic => &[
                "VARIAX_FAMILY_1_MODEL",
                "VARIAX_FAMILY_1_PARAM1",
                "VARIAX_FAMILY_1_PARAM2",
            ],
            Self::Bass => &[
                "VARIAX_FAMILY_2_MODEL",
                "VARIAX_FAMILY_2_PARAM1",
                "VARIAX_FAMILY_2_PARAM2",
                "VARIAX_FAMILY_2_PARAM3",
            ],
        }
    }
}
