//! The live events that can raise a desktop notification, as the web's DESKTOP_EVENT_CATALOG.
//! Keys are core's toggle keys under `settings.notifications.events`.

use serde_json::{Map, Value};

pub const CATALOG: [(&str, &[&str]); 4] = [
    ("notifications.group_challenges", &["challenge_rampage", "challenge_racing", "challenge_target", "challenge_collection", "challenge_dungeon"]),
    ("notifications.group_merchants", &["corruxion", "fluxion"]),
    ("notifications.group_rotations", &["chaos", "longshade", "wild_mana", "stampy", "daily_bonuses"]),
    ("notifications.group_game", &["server_status", "trove_news", "game_update", "giveaways", "activity"]),
];

pub fn label_id(key: &str) -> String {
    format!("notifications.event.{key}")
}

/// Only a saved `true` counts, as in the web.
pub fn is_on(notifications: &Map<String, Value>, key: &str) -> bool {
    notifications.get("events").and_then(|e| e.get(key)) == Some(&Value::Bool(true))
}

/// The `events` map with one key changed and every other saved key kept.
pub fn with(notifications: &Map<String, Value>, key: &str, on: bool) -> Value {
    let mut events = notifications.get("events").and_then(Value::as_object).cloned().unwrap_or_default();
    events.insert(key.to_string(), Value::Bool(on));
    Value::Object(events)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn toggling_keeps_other_events() {
        let n = json!({"enabled": true, "events": {"chaos": true, "future_event": true}}).as_object().unwrap().clone();
        assert_eq!(with(&n, "fluxion", true), json!({"chaos": true, "future_event": true, "fluxion": true}));
        assert_eq!(with(&n, "chaos", false), json!({"chaos": false, "future_event": true}));
        assert!(is_on(&n, "chaos") && !is_on(&n, "fluxion"));
        assert_eq!(with(&Map::new(), "stampy", true), json!({"stampy": true}));
    }

    #[test]
    fn every_event_has_a_label() {
        crate::i18n::set_language("en_US");
        let keys: Vec<&str> = CATALOG.iter().flat_map(|(_, k)| k.iter().copied()).collect();
        assert_eq!(keys.len(), 17);
        for (group, _) in CATALOG {
            assert_ne!(crate::i18n::t(group), group);
        }
        for key in keys {
            assert_ne!(crate::i18n::t(&label_id(key)), label_id(key));
        }
    }
}
