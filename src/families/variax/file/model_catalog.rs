//! The shared Variax body and pickup catalog.
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct ModelArt {
    pub kind: String,
    pub id: u32,
    pub name: String,
    pub image: String,
}

pub fn load_catalog() -> Vec<ModelArt> {
    serde_json::from_str(include_str!("../../../../assets/model-ui.json"))
        .expect("bundled model catalog")
}
