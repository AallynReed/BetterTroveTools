//! Stat names and how the codexes show a stat change.

use serde_json::{json, Value};

use crate::py;

pub fn stat_label_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "PhysicalDamage" => "Physical Damage",
        "SpellDamage" => "Magic Damage",
        "MaxHealth" => "Maximum Health",
        "MaxEnergy" => "Maximum Energy",
        "HealthRegen" => "Health Regen",
        "EnergyRegen" => "Energy Regen",
        "Stability" => "Stability",
        "CriticalHitChance" => "Critical Hit",
        "MovementSpeed" => "Movement Speed",
        "Jump" => "Jump",
        "Superstition" => "Superstition",
        "IncomingDamageMod" => "Incoming Damage",
        "OutgoingDamageMod" => "Damage",
        "MagicFind" => "Magic Find",
        "Mining" => "Lasermancy",
        "AttackSpeed" => "Attack Speed",
        "MaxFlasks" => "Flask Capacity",
        "CraftingSpeed" => "Crafting Speed",
        "CooldownSpeed" => "Cooldown Speed",
        "Acceleration" => "Acceleration",
        "TurningRate" => "Turning Rate",
        "ExperienceBoost" => "Experience Boost",
        "CriticalHitDamage" => "Critical Damage",
        "BattleFactor" => "Battle Factor",
        "ActionTimeMod" => "Action Time Mod",
        "PowerRank" => "Power Rank",
        "Glide" => "Glide",
        "ShootProjectileSpeedMultiplier" => "Projectile Speed",
        "RedGemStatBoost" => "Red Gem Stat Boost",
        "BlueGemStatBoost" => "Blue Gem Stat Boost",
        "YellowGemStatBoost" => "Yellow Gem Stat Boost",
        "DoubleHitChance" => "Double Hit",
        "JackpotExperience" => "Jackpot Experience",
        "GemEfficiency" => "Gem Efficiency",
        "AdventurineGainBoost" => "Adventurine",
        "ClubExperienceBoost" => "Club Experience Boost",
        "MaxExploration" => "Maximum Exploration",
        "JumpSpeedMultiplier" => "Jump Speed",
        "GreenGemStatBoost" => "Green Gem Stat Boost",
        "Light" => "Light",
        "Dark" => "Dark",
        "OpalGemStatBoost" => "Opal Gem Stat Boost",
        "MaxNCharge" => "Maximum N-Charge",
        "NChargeRegen" => "N-Charge Regen",
        "MaxArmor" => "Maximum Armor",
        _ => return None,
    })
}

/// `stat_label`: a `…Bonus` twin is named off the stat it scales.
pub fn stat_label(stat_name: &str) -> String {
    if let Some(base) = stat_name.strip_suffix("Bonus") {
        if let Some(label) = stat_label_of(base) {
            return format!("{} Bonus", label);
        }
    }
    stat_label_of(stat_name).map(str::to_string).unwrap_or_else(|| stat_name.to_string())
}

/// `format_float_value`: an integer when it is one, else up to six decimals.
pub fn format_float_value(value: f64) -> String {
    if (value - value.trunc()).abs() < 1e-9 {
        return py::int_str(value);
    }
    strip_zeros(format!("{:.6}", value))
}

pub fn strip_zeros(s: String) -> String {
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn format_stat_display(value: f64, is_percent: bool) -> String {
    if is_percent {
        let r = value.round_ties_even();
        if (value - r).abs() < 1e-9 {
            return format!("{}%", py::int_str(r));
        }
        return format!("{}%", strip_zeros(format!("{:.1}", value)));
    }
    format_float_value(value)
}

/// One stat change (`StatMod`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mod<'a> {
    pub stat: &'a str,
    /// `KModType`: MultiplySum, Add, Multiply, Set, ...
    pub kind: &'a str,
    pub change: f64,
    pub name: &'a str,
}

impl<'a> Mod<'a> {
    /// `None` when the stat or its type is not a named enum value.
    pub fn read(v: &'a Value) -> Option<Mod<'a>> {
        Some(Mod { stat: v["stat"].as_str()?, kind: v["type"].as_str()?, change: v["change"].as_f64()?, name: v["name"].as_str().unwrap_or("") })
    }

    /// A MultiplySum change shows as the stat's `…Bonus` twin.
    pub fn stat_name(&self) -> String {
        if self.kind == "MultiplySum" {
            format!("{}Bonus", self.stat)
        } else {
            self.stat.to_string()
        }
    }

    /// The value shown and whether it is a percentage.
    pub fn display_value(&self) -> (f64, bool) {
        let v = self.change;
        match self.kind {
            "MultiplySum" => (v * 100.0, true),
            "Multiply" => ((v - 1.0) * 100.0, true),
            "Add" => match self.stat {
                "CriticalHitChance" => (v / 10.0, true),
                "CriticalHitDamage" | "AttackSpeed" => (v, true),
                _ => (v, false),
            },
            _ => (v, false),
        }
    }

    /// `25% Magic Damage Bonus`.
    pub fn line(&self) -> String {
        let (value, percent) = self.display_value();
        py::strip(&format!("{} {}", format_stat_display(value, percent), stat_label(&self.stat_name()))).to_string()
    }

    /// The ally codex's stat object.
    pub fn ally_stat(&self) -> Value {
        let (value, percent) = self.display_value();
        let shown = format_stat_display(value, percent);
        let number: f64 = shown.trim_end_matches('%').parse().unwrap_or(value);
        json!({
            "text": self.line(),
            "name": stat_label(&self.stat_name()),
            "value": number,
            "display_value": shown,
            "is_percent": percent,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_lines() {
        let m = |stat, kind, change| Mod { stat, kind, change, name: "" };
        assert_eq!(m("SpellDamage", "MultiplySum", 0.25).line(), "25% Magic Damage Bonus");
        assert_eq!(m("CriticalHitChance", "Add", 15.0).line(), "1.5% Critical Hit");
        assert_eq!(m("IncomingDamageMod", "Multiply", 0.9).line(), "-10% Incoming Damage");
        assert_eq!(m("Light", "Add", 200.0).line(), "200 Light");
        assert_eq!(m("ExperienceBoost", "MultiplySum", 0.005).ally_stat()["value"], 0.5);
    }
}
