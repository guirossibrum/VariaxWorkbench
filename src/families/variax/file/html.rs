//! Render the library columns used by the original HTML export.
use super::{
    document::EditorDocument,
    preset::{PresetFile, PresetText},
};

pub fn render_model_list(document: &EditorDocument) -> String {
    let mut html = String::from(concat!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">",
        "<title>Variax Model List</title>",
        "<style>table{border-collapse:collapse;width:100%}th,td{padding:.4rem;text-align:left}",
        ".notes{white-space:pre-wrap}</style></head><body><table>\n",
        "<thead><tr><th>Location</th><th>Name</th><th>Notes</th></tr></thead>\n"
    ));
    if let Some(banks) = document.banks() {
        let fixed = document.bundle().is_some_and(|bundle| bundle.fixed);
        for bank in banks {
            html.push_str("<tbody><tr><th colspan=\"3\" scope=\"rowgroup\">");
            escape_html(&mut html, &bank.name);
            html.push_str("</th></tr>\n");
            for (slot, model) in bank.presets().iter().enumerate() {
                let location = if fixed {
                    ["B", "BM", "M", "MN", "N"][slot % 5].into()
                } else {
                    (slot + 1).to_string()
                };
                write_model(&mut html, &location, model);
            }
            html.push_str("</tbody>\n");
        }
    } else if let Some(model) = document.selected_preset() {
        // The offline editor also accepts an individual model file.
        html.push_str("<tbody>\n");
        write_model(&mut html, "1", model);
        html.push_str("</tbody>\n");
    }
    html.push_str("</table></body></html>\n");
    html
}

fn write_model(html: &mut String, location: &str, model: &PresetFile) {
    html.push_str("<tr><td>");
    html.push_str(location);
    html.push_str("</td><td>");
    escape_html(html, model.name());
    html.push_str("</td><td class=\"notes\">");
    if let Ok(notes) = model.metadata(PresetText::Notes) {
        escape_html(html, &notes);
    }
    html.push_str("</td></tr>\n");
}

fn escape_html(html: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            '\'' => html.push_str("&#39;"),
            _ => html.push(character),
        }
    }
}
