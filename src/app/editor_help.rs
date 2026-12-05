//! Offline editor Help content shared by the desktop and CLI.

use crate::variax_preferences::EditorFamily;

pub struct Topic {
    pub title: &'static str,
    pub body: &'static str,
    #[cfg(feature = "gui")]
    pub picture: Option<Picture>,
}

#[cfg(feature = "gui")]
pub struct Picture {
    pub id: &'static str,
    pub png: &'static [u8],
}

#[cfg(feature = "gui")]
impl Picture {
    pub fn caption(&self) -> Option<&'static str> {
        include_str!("../../assets/ui/help/captions.tsv")
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find_map(|(id, caption)| (id == self.id && !caption.is_empty()).then_some(caption))
    }
}

macro_rules! topic {
    ($id:literal, $title:literal, $body:literal) => {
        Topic {
            title: $title,
            body: $body,
            #[cfg(feature = "gui")]
            picture: Some(Picture {
                id: $id,
                png: include_bytes!(concat!("../../assets/ui/help/", $id, ".png")),
            }),
        }
    };
}

pub fn topics(family: EditorFamily) -> &'static [Topic] {
    match family {
        EditorFamily::Podxt => &[
            topic!(
                "podxt-setup",
                "Setup",
                "Connect the PODxt Live over USB and wait for it to appear in the connection list. Open its editor there. Refresh reloads the device library. You can open a saved tone or bundle and work offline."
            ),
            topic!(
                "podxt-tonelocker",
                "Tone Locker",
                "Use Tone Locker to browse your files and the PODxt Live banks. A click highlights an entry and a double-click selects it for editing. Preferences controls whether a double-click also brings the editor forward. Sync applies the staged changes you review for the connected PODxt."
            ),
            topic!(
                "podxt-editor",
                "Editor",
                "Select a channel and adjust the amp, cabinet and effect blocks. The tone metadata travels with a file copy. Save a copy to keep a tone on your computer. Device storage is available through the editor and Tone Locker."
            ),
            Topic {
                title: "Online",
                body: "CustomTone and online support are unavailable in this version. You can open downloaded tone and bundle files from your computer.",
                #[cfg(feature = "gui")]
                picture: None,
            },
            topic!(
                "podxt-other",
                "Other topics",
                "A tone file holds one tone. A bundle holds banks. A collection can group tones in folders. Use the Window menu to bring up the editor or Tone Locker. Find the editor's keyboard shortcuts below."
            ),
        ],
        EditorFamily::Variax => &[
            topic!(
                "variax-setup",
                "Setup",
                "Connect the Variax 300 or 600 to the PODxt Live with a Variax Digital Interface cable, then connect the PODxt Live over USB. Open the Variax editor when the linked guitar appears. For offline editing, open a saved model, bundle or collection."
            ),
            topic!(
                "variax-tonelocker",
                "Tone Locker",
                "Open Tone Locker from the Window menu to browse the current library. Double-click a model to select it. Use the library actions to make file copies or export the model list. Device writes and Sync are available through their respective editor commands."
            ),
            topic!(
                "variax-editor",
                "Guitar editor",
                "Choose a body and pickups, then adjust their position, angle and wiring where the model supports them. The Controls pane holds the volume and tone circuit settings. Auto Select Control Values uses values appropriate to the chosen pickup types."
            ),
            topic!(
                "variax-tuning",
                "Tuning editor",
                "In the Alternate tuning card below the guitar, adjust each string's offset or choose a tuning from Presets. Changing offsets or applying a preset preserves the Enable setting. Saved offsets stay inactive while Enable is off. Twelve-string controls set the shifted string's pitch, detune and mix on models that support them."
            ),
        ],
    }
}

#[cfg(all(feature = "gui", test))]
mod tests {
    use super::*;

    #[test]
    fn illustrated_topics_have_decodable_pictures_and_placeholder_captions() {
        let mut ids = std::collections::BTreeSet::new();
        for family in [EditorFamily::Podxt, EditorFamily::Variax] {
            for topic in topics(family) {
                if topic.title == "Online" {
                    assert!(topic.picture.is_none());
                    continue;
                }
                let picture = topic.picture.as_ref().unwrap();
                assert!(ids.insert(picture.id));
                let image =
                    image::load_from_memory_with_format(picture.png, image::ImageFormat::Png)
                        .unwrap();
                assert!(image.width() > 0 && image.height() > 0);
                assert!(picture.caption().unwrap().starts_with("Placeholder from "));
            }
        }
        assert_eq!(ids.len(), 8);
    }
}
