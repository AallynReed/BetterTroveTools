//! The Star Chart templates file: one JSON object of name to build code, as star_chart.js writes it.

use serde_json::{Map, Value};

pub const FILE_NAME: &str = "star_chart_templates.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bad {
    /// Not JSON, or JSON that is not an object.
    Invalid,
    /// An object with no named string entries.
    Empty,
}

/// `JSON.stringify(templates, null, 2)`, keeping the saved order.
pub fn to_json(templates: &[(String, String)]) -> String {
    let map: Map<String, Value> = templates.iter().map(|(n, c)| (n.clone(), Value::String(c.clone()))).collect();
    serde_json::to_string_pretty(&Value::Object(map)).expect("a JSON value always serializes")
}

/// The entries the web import keeps: a non-empty name and a string code.
pub fn parse(text: &str) -> Result<Vec<(String, String)>, Bad> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) else { return Err(Bad::Invalid) };
    let entries: Vec<(String, String)> = map
        .into_iter()
        .filter_map(|(k, v)| match v {
            Value::String(code) if !k.is_empty() => Some((k, code)),
            _ => None,
        })
        .collect();
    if entries.is_empty() {
        Err(Bad::Empty)
    } else {
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn gems_templates_round_trip_in_order() {
        let list = pairs(&[("zeta", "eNozAAAAMgAy"), ("Alpha", "x\"y\\z"), ("Ünï 💎", ""), ("10", "n")]);
        let text = to_json(&list);
        assert_eq!(parse(&text).unwrap(), list);
    }

    #[test]
    fn gems_templates_match_web_layout() {
        let text = to_json(&pairs(&[("B", "2"), ("A", "1")]));
        assert_eq!(text, "{\n  \"B\": \"2\",\n  \"A\": \"1\"\n}");
    }

    #[test]
    fn gems_templates_keep_only_named_strings() {
        let got = parse("\u{feff} {\"a\": \"x\", \"\": \"y\", \"n\": 1, \"o\": {}, \"l\": [], \"z\": null, \"e\": \"\"} ").unwrap();
        assert_eq!(got, pairs(&[("a", "x"), ("e", "")]));
        let got = parse("{\"z\": \"1\", \"m\": 2, \"a\": \"3\"}").unwrap();
        assert_eq!(got, pairs(&[("z", "1"), ("a", "3")]));
    }

    #[test]
    fn gems_templates_duplicate_name_keeps_last_value() {
        assert_eq!(parse("{\"b\": \"1\", \"a\": \"2\", \"b\": \"3\"}").unwrap(), pairs(&[("b", "3"), ("a", "2")]));
    }

    #[test]
    fn gems_templates_reject_bad_files() {
        for bad in ["", "not json", "{\"a\": \"x\"", "[]", "[{\"a\": \"x\"}]", "\"text\"", "5", "null", "true"] {
            assert_eq!(parse(bad), Err(Bad::Invalid), "{bad:?}");
        }
        for empty in ["{}", "{\"a\": 1}", "{\"\": \"x\"}"] {
            assert_eq!(parse(empty), Err(Bad::Empty), "{empty:?}");
        }
    }
}
