//! Offline editor help content shared by the desktop and CLI.

use crate::variax_preferences::EditorFamily;

pub struct Topic {
    pub title: &'static str,
    pub body: &'static str,
}

pub fn topics(family: EditorFamily) -> &'static [Topic] {
    match family {
        EditorFamily::Podxt => &[
            Topic {
                title: "Setup",
                body: "Connect the PODxt Live and select its editor from the connection list. Use Refresh to reload its banks.",
            },
            Topic {
                title: "Tone Locker",
                body: "Browse tone files and the PODxt Live banks. Select a tone to inspect it. Use Sync to transfer pending changes to the device.",
            },
            Topic {
                title: "Editor",
                body: "Choose a channel and adjust the amp and effects. Save a tone file to preserve a local copy.",
            },
            Topic {
                title: "Online",
                body: "Help Online opens the Line 6 support page in your browser.",
            },
            Topic {
                title: "Other topics",
                body: "Use File to open or save a tone. Use Window to switch between the editor and Tone Locker.",
            },
        ],
        EditorFamily::Variax => &[
            Topic {
                title: "Setup",
                body: "Connect the Variax through a supported link and select its editor from the connection list.",
            },
            Topic {
                title: "Tone Locker",
                body: "Browse models and bundles. Select a model to edit it. Use Sync to transfer library edits when the device is connected.",
            },
            Topic {
                title: "Guitar editor",
                body: "Choose a body and pickups. Adjust the positions, controls and wiring for the selected model.",
            },
            Topic {
                title: "Tuning editor",
                body: "Set alternate tuning and twelve-string values for each string. Use a tuning preset as a starting point.",
            },
        ],
    }
}

pub fn support_url(family: EditorFamily) -> &'static str {
    match family {
        EditorFamily::Podxt => {
            "http://www.line6.com/dispatch/line6edit.html?page=support&appver=3.06"
        }
        EditorFamily::Variax => {
            "http://www.line6.com/dispatch/workbench.html?page=support&appver=1.75"
        }
    }
}
