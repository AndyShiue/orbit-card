use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

// The editor, validation and renderer all use this shop order.
pub static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/catalog.json")).expect("bundled shop catalog")
});

#[derive(Deserialize, Serialize)]
pub struct Catalog {
    pub upgrades: Vec<UpgradeSpec>,
    pub modules: Vec<Module>,
    pub darwinium: Vec<Augment>,
    pub logits: Vec<Augment>,
}

#[derive(Deserialize, Serialize)]
pub struct UpgradeSpec {
    pub name: String,
    pub sprite: String,
}

#[derive(Deserialize, Serialize)]
pub struct Module {
    pub name: String,
    pub letter: String,
    #[serde(rename(deserialize = "base"))]
    pub colors: ModuleColors,
    pub effects: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Stat {
    Entropy,
    Idea,
    SimulationSpeed,
}

#[derive(Deserialize, Serialize)]
pub struct Augment {
    pub name: String,
    pub sprite: String,
    pub stat: Stat,
    // Whole percent above the base rate.
    pub bonus: u16,
}

#[derive(Deserialize, Serialize)]
#[serde(try_from = "String")]
pub struct ModuleColors {
    pub base: String,
    pub glyph: String,
    pub back: String,
    pub rim: String,
    pub effect: String,
    pub edge: String,
}

impl TryFrom<String> for ModuleColors {
    type Error = &'static str;

    fn try_from(color: String) -> Result<Self, Self::Error> {
        let hex = color
            .strip_prefix('#')
            .filter(|s| s.len() == 6)
            .ok_or("Expected #RRGGBB")?;
        let rgb = u32::from_str_radix(hex, 16).map_err(|_| "Invalid module color")?;
        Ok(module_colors(rgb))
    }
}

// Scale saturation and value while retaining hue. Interpolate from the
// brightest channel so the same operation also works for neutral colors.
fn module_colors(rgb: u32) -> ModuleColors {
    let [_, r, g, b] = rgb.to_be_bytes();
    let high = r.max(g).max(b) as f32;
    let range = (high - r.min(g).min(b) as f32).max(1.);
    let shade = |sat: f32, value: f32| {
        let v = (high * value).min(255.);
        let s = (range * sat / high.max(1.)).min(1.);
        let channel = |c: u8| (v * (1. - s * (high - c as f32) / range)).round() as u8;
        format!("#{:02x}{:02x}{:02x}", channel(r), channel(g), channel(b))
    };
    ModuleColors {
        base: format!("#{rgb:06x}"),
        glyph: shade(1.18, 1.2),
        back: shade(0.78, 0.49),
        rim: shade(0.9, 1.24),
        effect: shade(1., 0.844),
        edge: shade(0.84, 2.66),
    }
}

pub fn tap_resource(key: &str) -> Option<&'static str> {
    match key {
        "entropy_tap" => Some("entropy"),
        "idea_tap" => Some("idea"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_art() {
        let c = &*CATALOG;
        let images = &crate::artwork::ART.images;
        let has = |key: &str| match tap_resource(key) {
            Some(resource) => images.contains_key(resource) && images.contains_key("hand"),
            None => images.contains_key(key),
        };
        assert!(!c.upgrades.is_empty());
        assert!(!c.modules.is_empty());
        assert!(!c.darwinium.is_empty());
        assert!(!c.logits.is_empty());
        let mut names = std::collections::HashSet::new();
        for entry in &c.upgrades {
            assert!(
                names.insert(&entry.name) && has(&entry.sprite),
                "{}",
                entry.name
            );
        }
        for module in &c.modules {
            assert!(names.insert(&module.name));
            assert!(module.effects.iter().all(|key| has(key)));
        }
        for (shop, speed) in [(&c.darwinium, false), (&c.logits, true)] {
            for item in shop {
                assert!(
                    names.insert(&item.name) && has(&item.sprite),
                    "{}",
                    item.name
                );
                assert_eq!(item.stat == Stat::SimulationSpeed, speed);
                assert!(item.bonus > 0);
            }
        }
    }
}
