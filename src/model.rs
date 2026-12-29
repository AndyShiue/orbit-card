use crate::catalog::{CATALOG, Stat};
use serde::{Deserialize, Serialize};

pub static EXAMPLE: std::sync::LazyLock<Progress> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("../example.json")).expect("bundled example")
});

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    #[serde(default)]
    pub player: String,
    #[serde(default)]
    pub date: String,
    pub level: String,
    pub metabits: String,
    pub knowledge: String,
    #[serde(default)]
    pub event_badges: String,
    #[serde(default)]
    pub upgrades: Vec<Upgrade>,
    #[serde(default)]
    pub modules: Vec<String>,
    #[serde(default)]
    pub darwinium: Vec<String>,
    #[serde(default)]
    pub logits: Vec<String>,
    #[serde(default)]
    pub customize: String,
    #[serde(default)]
    pub total_overrides: AugmentTotals,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct AugmentTotals {
    pub entropy: String,
    pub idea: String,
    pub simulation_speed: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Upgrade {
    pub name: String,
    pub multiplier: String,
}

fn check(label: &str, text: &str, max: usize) -> Result<(), String> {
    if text.chars().count() > max || text.chars().any(char::is_control) {
        return Err(format!(
            "{label} must be a single line of up to {max} characters."
        ));
    }
    Ok(())
}

pub fn multiplier(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let sign = ['x', 'X', '×'];
    let value = text
        .strip_prefix(sign)
        .or_else(|| text.strip_suffix(sign))
        .unwrap_or(text)
        .trim();
    // Validate the notation as text. Game values can exceed f64's range.
    let (base, exp) = value
        .split_once(['e', 'E'])
        .map_or((value, None), |(b, e)| (b, Some(e)));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let ok_base = base.split_once(['.', ',']).map_or_else(
        || digits(base),
        |(whole, part)| (whole.is_empty() || digits(whole)) && digits(part),
    );
    if !ok_base || exp.is_some_and(|e| !digits(e.strip_prefix(['+', '-']).unwrap_or(e))) {
        return Err("Enter one multiplier, such as 2.45 or ×2.45.".into());
    }
    Ok(format!("×{value}"))
}

fn checked_multiplier(label: &str, text: &str) -> Result<String, String> {
    check(label, text, 18)?;
    multiplier(text).map_err(|e| format!("{label} — {e}"))
}

// The Primary shop multiplies unrounded factors separately for each stat.
// Match its one decimal for Darwinium and one or two for Logits.
fn display_product(product: f64, speed: bool) -> String {
    let scale = if speed { 100. } else { 10. };
    let scaled = product * scale;
    // A decimal midpoint can be a few ulps low after repeated multiplication.
    let rounded = (scaled + 64. * f64::EPSILON * scaled).round() / scale;
    let mut result = format!("×{rounded:.2}");
    if result.ends_with('0') {
        result.pop();
    }
    result
}

fn check_selection<'a>(
    label: &str,
    selected: impl Iterator<Item = &'a String>,
    catalog: impl Iterator<Item = &'a String>,
) -> Result<(), String> {
    let mut available: std::collections::HashSet<_> = catalog.collect();
    for name in selected {
        if !available.remove(name) {
            return Err(format!("Unknown or repeated {label}: {name}"));
        }
    }
    Ok(())
}

impl Progress {
    pub fn calculated_totals(&self) -> AugmentTotals {
        let (mut entropy, mut idea, mut speed) = (1., 1., 1.);
        for (selected, shop) in [
            (&self.darwinium, &CATALOG.darwinium),
            (&self.logits, &CATALOG.logits),
        ] {
            for item in shop.iter().filter(|item| selected.contains(&item.name)) {
                let factor = 1. + f64::from(item.bonus) / 100.;
                match item.stat {
                    Stat::Entropy => entropy *= factor,
                    Stat::Idea => idea *= factor,
                    Stat::SimulationSpeed => speed *= factor,
                }
            }
        }
        AugmentTotals {
            entropy: display_product(entropy, false),
            idea: display_product(idea, false),
            simulation_speed: display_product(speed, true),
        }
    }

    pub fn display_totals(&self) -> Result<AugmentTotals, String> {
        self.apply_overrides(self.calculated_totals())
    }

    fn apply_overrides(&self, mut totals: AugmentTotals) -> Result<AugmentTotals, String> {
        let manual = &self.total_overrides;
        for (label, value, dest) in [
            ("Entropy", &manual.entropy, &mut totals.entropy),
            ("Idea", &manual.idea, &mut totals.idea),
            (
                "Simulation Speed",
                &manual.simulation_speed,
                &mut totals.simulation_speed,
            ),
        ] {
            if !value.trim().is_empty() {
                *dest = checked_multiplier(label, value)?;
            }
        }
        Ok(totals)
    }

    pub fn validate(&self) -> Result<(), String> {
        check("Player name", &self.player, 32)?;
        check("Date", &self.date, 16)?;
        check("Research Level", &self.level, 8)?;
        if !self.level.trim().bytes().all(|c| c.is_ascii_digit()) {
            return Err("Research Level must be a whole number.".into());
        }
        check("Event Badges", &self.event_badges, 12)?;
        if !self.event_badges.trim().bytes().all(|c| c.is_ascii_digit()) {
            return Err("Event Badges must be a non-negative whole number.".into());
        }
        check("Metabits Earned", &self.metabits, 32)?;
        check("Knowledge Earned", &self.knowledge, 32)?;
        self.apply_overrides(AugmentTotals::default())?;
        checked_multiplier("Customize", &self.customize)?;
        check_selection(
            "upgrade",
            self.upgrades.iter().map(|u| &u.name),
            CATALOG.upgrades.iter().map(|item| &item.name),
        )?;
        for upgrade in &self.upgrades {
            if checked_multiplier(&upgrade.name, &upgrade.multiplier)?.is_empty() {
                return Err(format!("{} — Enter a multiplier.", upgrade.name));
            }
        }
        check_selection(
            "module",
            self.modules.iter(),
            CATALOG.modules.iter().map(|item| &item.name),
        )?;
        check_selection(
            "Darwinium augment",
            self.darwinium.iter(),
            CATALOG.darwinium.iter().map(|item| &item.name),
        )?;
        check_selection(
            "Logits augment",
            self.logits.iter(),
            CATALOG.logits.iter().map(|item| &item.name),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_are_independent_products_and_ignore_duplicates() {
        let mut p = Progress::default();
        assert_eq!(p.calculated_totals().entropy, "×1.0");
        p.darwinium = ["Amoeba", "Amoeba", "Anteater", "Galileo's Telescope"]
            .map(String::from)
            .into();
        assert!(p.validate().is_err());
        p.logits = ["Pyramids", "Bacteriophage"].map(String::from).into();
        p.customize = "12".into();
        let t = p.display_totals().unwrap();
        assert_eq!(t.entropy, "×2.2");
        assert_eq!(t.idea, "×1.3");
        assert_eq!(t.simulation_speed, "×1.37");
    }

    #[test]
    fn owning_all_augments_includes_every_bonus_for_each_stat() {
        let all = Progress {
            darwinium: CATALOG.darwinium.iter().map(|a| a.name.clone()).collect(),
            logits: CATALOG.logits.iter().map(|a| a.name.clone()).collect(),
            ..Default::default()
        };
        let expected = |stat| {
            let product = CATALOG
                .darwinium
                .iter()
                .chain(&CATALOG.logits)
                .filter(|item| item.stat == stat)
                .map(|item| (100. + f64::from(item.bonus)) / 100.)
                .product();
            display_product(product, stat == Stat::SimulationSpeed)
        };
        let totals = all.calculated_totals();
        assert_eq!(totals.entropy, expected(Stat::Entropy));
        assert_eq!(totals.idea, expected(Stat::Idea));
        assert_eq!(totals.simulation_speed, expected(Stat::SimulationSpeed));
    }

    #[test]
    fn only_catalog_items_affect_totals_and_manual_values_can_be_cleared() {
        let mut p: Progress = EXAMPLE.clone();
        let t = p.calculated_totals();
        assert_eq!(t.entropy, "×7.4");
        assert_eq!(t.idea, "×3.8");
        assert_eq!(t.simulation_speed, "×18.71");
        p.logits.push("A new artifact".into());
        assert_eq!(p.calculated_totals(), t);
        assert!(p.validate().is_err());
        p.logits.pop();
        p.total_overrides.simulation_speed = "20.30x".into();
        assert_eq!(p.display_totals().unwrap().simulation_speed, "×20.30");
        assert_eq!(p.display_totals().unwrap().idea, t.idea);
        p.total_overrides.entropy = "-2".into();
        assert!(p.validate().is_err());
        p.total_overrides = AugmentTotals::default();
        assert_eq!(p.display_totals().unwrap(), t);
    }

    #[test]
    fn normalize_only_one_multiplier() {
        for s in ["2.50", "×2.50", "2.50 x", "X 2.50"] {
            assert_eq!(multiplier(s).unwrap(), "×2.50");
        }
        assert_eq!(multiplier("1.2e800").unwrap(), "×1.2e800");
        for bad in ["2.5x3", "x", "×2×", "1.2.3", "4e", "-1", "NaN"] {
            assert!(multiplier(bad).is_err());
        }
    }

    #[test]
    fn round_trip() {
        let mut data: Progress = EXAMPLE.clone();
        data.knowledge = "9.990e12345".into();
        data.validate().unwrap();
        let saved = serde_json::to_vec(&data).unwrap();
        assert_eq!(serde_json::from_slice::<Progress>(&saved).unwrap(), data);
    }

    #[test]
    fn badge_count_is_optional_and_whole() {
        let mut p: Progress =
            serde_json::from_str(r#"{"level":"","metabits":"","knowledge":""}"#).unwrap();
        assert_eq!(p.event_badges, "");
        for s in ["", "0", "1234"] {
            p.event_badges = s.into();
            p.validate().unwrap();
        }
        for s in ["-5", "1.2", "×5", "1e4", "1234567890123"] {
            p.event_badges = s.into();
            assert!(p.validate().is_err());
        }
    }

    #[test]
    fn reject_invalid_input() {
        let mut p = Progress {
            level: "2.1".into(),
            ..Default::default()
        };
        assert!(p.validate().is_err());
        p.level.clear();
        p.modules = vec!["Alpha".into(), "Alpha".into()];
        assert!(p.validate().is_err());
        p.modules = vec!["Unlisted".into()];
        assert!(p.validate().is_err());
        assert!(serde_json::from_str::<Progress>("{}").is_err());
    }
}
