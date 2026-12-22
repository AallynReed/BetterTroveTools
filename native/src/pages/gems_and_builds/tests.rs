use std::path::PathBuf;
use std::sync::Once;

use serde_json::{json, Value};

const SCRATCH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../target/native-tests/gems");

pub fn core_ready() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/native-tests/profile"));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("APPDATA", &dir);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        btt_core::init(Box::new(crate::host::NativeHost), root, true, None);
    });
}

pub fn call(name: &str, args: Vec<Value>) -> Value {
    core_ready();
    btt_core::call(name, args).expect("endpoint exists").expect("endpoint ran")
}

#[test]
fn gems_text_ids_resolve() {
    crate::i18n::set_language("en_US");
    let sources = [include_str!("builds.rs"), include_str!("star.rs"), include_str!("evaluator.rs"), include_str!("simulator.rs"), include_str!("mod.rs"), include_str!("ui.rs")];
    let mut missing = Vec::new();
    let mut seen = 0;
    for src in sources {
        for (i, part) in src.split('"').enumerate() {
            let id_like = i % 2 == 1 && part.contains('.') && !part.ends_with(".png") && !part.ends_with(".csv") && part.starts_with(|c: char| c.is_ascii_lowercase()) && part != "gems.gem_builds.group_undefined" && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
            if id_like && part.split('.').count() >= 2 && !part.starts_with('.') {
                seen += 1;
                if crate::i18n::t(part) == part {
                    missing.push(part.to_string());
                }
            }
        }
    }
    assert!(seen > 150, "only {seen} ids found");
    assert!(missing.is_empty(), "unresolved ids: {missing:?}");
}

#[test]
fn gems_builds_decode_for_every_goal() {
    for goal in ["Light", "Farm", "Health"] {
        let cfg = json!({"character": "Boomeranger", "subclass": "Knight", "build_type": goal, "ally": "boot_clown", "ally_buff": true, "high_precision": false, "food": "", "light": 0, "critical_damage_count": 3, "berserker_battler": false, "litany": false, "subclass_active": false, "no_face": false, "star_chart": "", "bounty_hunt": false});
        let reply = call("calculate_gem_builds", vec![cfg]);
        let builds: Vec<super::api::Build> = serde_json::from_value(reply["builds"].clone()).unwrap_or_else(|e| panic!("{goal}: {e}"));
        assert!(!builds.is_empty(), "{goal}: no builds");
    }
}

#[test]
#[ignore]
fn gems_probe_shapes() {
    let out = PathBuf::from(SCRATCH).join("probe");
    std::fs::create_dir_all(&out).unwrap();
    let dump = |name: &str, v: &Value| std::fs::write(out.join(format!("{name}.json")), serde_json::to_string_pretty(v).unwrap()).unwrap();
    for name in ["get_trove_classes", "get_food_data", "get_ally_data", "get_star_chart_templates", "get_calculated_star_chart", "get_gem_lookups", "load_gem_storage"] {
        dump(name, &call(name, vec![]));
    }
    let cfg = json!({"character": "Boomeranger", "subclass": "Knight", "build_type": "Light", "ally": "boot_clown", "ally_buff": true, "high_precision": false, "food": "", "light": 0, "critical_damage_count": 3, "berserker_battler": false, "litany": false, "subclass_active": false, "no_face": false, "star_chart": "", "bounty_hunt": false});
    dump("calculate_gem_builds", &call("calculate_gem_builds", vec![cfg]));
    dump("optimize_gem_health", &call("optimize_gem_health", vec![json!({"character": "Boomeranger", "star_chart": null, "weapon_ch": false, "ring_ch": false, "hat_health": false, "face_health": false, "high_precision": false})]));
    dump("evaluate_gem_simple", &call("evaluate_gem_simple", vec![json!({"type": 1, "tier": 4, "power_rank": 2000, "level": 10})]));
    let full = json!({"type": 1, "tier": 4, "level": 10, "stats": [{"type": 1, "value": 2000, "extra_containers": 0}, {"type": 2, "value": 50, "extra_containers": 1}, {"type": 3, "value": 10, "extra_containers": 1}]});
    dump("evaluate_gem", &call("evaluate_gem", vec![full.clone()]));
    dump("guess_gem_stats", &call("guess_gem_stats", vec![full.clone()]));
    dump("simulate_next_focus", &call("simulate_next_focus", vec![full]));
    dump("get_gem_stat_range", &call("get_gem_stat_range", vec![json!({"tier": 4, "type": 1, "stat_type": 1, "element": 1, "level": 10, "extra_containers": 0})]));
    let gem = call("create_gem", vec![json!({"type": 2, "tier": 4, "element": 1, "level": 1})]);
    dump("create_gem", &gem);
    dump("level_up_gem", &call("level_up_gem", vec![gem["gem"].clone()]));
}
