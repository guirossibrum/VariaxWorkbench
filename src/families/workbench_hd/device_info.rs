//! Presentation of already-observed Workbench HD connection details.
//!
//! This module neither discovers nor queries a device. Missing observations
//! stay unavailable rather than being inferred from a product or route.

use super::model::Wb2ModelByte;

/// A known interface model, selected from verified attachment metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interface {
    VariaxUsb,
    PodHd500,
    PodHd500x,
    PodHdPro,
    PodHdProX,
    Helix,
    HelixLt,
    HelixRack,
}

impl Interface {
    pub const fn label(self) -> &'static str {
        match self {
            Self::VariaxUsb => "Variax USB Interface",
            Self::PodHd500 => "POD HD500",
            Self::PodHd500x => "POD HD500X",
            Self::PodHdPro => "POD HD Pro",
            Self::PodHdProX => "POD HD Pro X",
            Self::Helix => "Helix",
            Self::HelixLt => "Helix LT",
            Self::HelixRack => "Helix Rack",
        }
    }

    /// Art for the exact interface. Plain POD HD Pro has no approved art.
    pub const fn artwork(self) -> Option<&'static str> {
        match self {
            Self::VariaxUsb => Some("workbench-hd/variax-usb-interface.png"),
            Self::PodHd500 => Some("workbench-hd/pod-hd500.png"),
            Self::PodHd500x => Some("workbench-hd/pod-hd500x.png"),
            Self::PodHdPro => None,
            Self::PodHdProX => Some("workbench-hd/pod-hd-pro-x.png"),
            Self::Helix => Some("workbench-hd/helix.png"),
            Self::HelixLt => Some("workbench-hd/helix-lt.png"),
            Self::HelixRack => Some("workbench-hd/helix-rack.png"),
        }
    }
}

/// Identity already verified by the caller's existing detection workflow.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observation {
    pub product: Option<String>,
    pub model: Option<Wb2ModelByte>,
    pub firmware: Option<String>,
    pub interface: Option<Interface>,
}

impl Observation {
    pub fn device_label(&self) -> Option<String> {
        let product = self.product.as_deref()?;
        Some(match self.model {
            Some(model) => model.device_info_label().apply(product).into_owned(),
            None => product.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_missing_identity_and_applies_only_observed_model() {
        let mut info = Observation::default();
        assert_eq!(info.device_label(), None);
        info.model = Some(Wb2ModelByte::from_byte(5));
        assert_eq!(info.device_label(), None);
        info.product = Some("James Tyler Variax".into());
        assert_eq!(info.device_label().as_deref(), Some("Variax Standard"));
        info.model = Some(Wb2ModelByte::from_byte(1));
        assert_eq!(
            info.device_label().as_deref(),
            Some("James Tyler Variax (JTV-69)")
        );
        info.model = None;
        assert_eq!(info.device_label().as_deref(), Some("James Tyler Variax"));
        assert_eq!(info.firmware, None);
        assert_eq!(info.interface, None);
    }

    #[test]
    fn interface_art_is_specific_and_plain_pro_has_no_substitute() {
        let cases = [
            (Interface::VariaxUsb, "variax-usb-interface.png"),
            (Interface::PodHd500, "pod-hd500.png"),
            (Interface::PodHd500x, "pod-hd500x.png"),
            (Interface::PodHdProX, "pod-hd-pro-x.png"),
            (Interface::Helix, "helix.png"),
            (Interface::HelixLt, "helix-lt.png"),
            (Interface::HelixRack, "helix-rack.png"),
        ];
        for (interface, name) in cases {
            assert_eq!(
                interface.artwork(),
                Some(format!("workbench-hd/{name}").as_str())
            );
            assert!(!interface.label().is_empty());
        }
        assert_eq!(Interface::PodHdPro.artwork(), None);
    }
}
