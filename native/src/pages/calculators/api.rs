//! Calculators' endpoints: saved star chart builds and the build code parser.

use iced::Task;
use btt_core::calculators::{star_mf, StarMf};
use serde_json::{json, Value};

use crate::core::typed;

/// Saved star chart builds as `(name, code)`, in saved order. A failed read is an empty list,
/// as on the web.
pub fn templates() -> Task<Result<Vec<(String, String)>, String>> {
    typed("get_star_chart_templates", vec![], |v| {
        let templates = v.get("templates").or_else(|| v.get("data").and_then(|d| d.get("templates"))).and_then(Value::as_object);
        Ok(templates.map(|m| m.iter().map(|(k, c)| (k.clone(), c.as_str().unwrap_or_default().to_string())).collect()).unwrap_or_default())
    })
}

/// How many nodes a build code takes and the magic find it adds. An unreadable code is an error.
pub fn parse_code(code: String) -> Task<Result<(u64, StarMf), String>> {
    typed("parse_star_chart_code", vec![json!(code)], |v| {
        let data = if v.get("success").is_some() { v.get("data").cloned().unwrap_or(Value::Null) } else { v };
        let paths = data.get("paths_count").and_then(Value::as_f64).unwrap_or(0.0);
        if paths <= 0.0 {
            return Err("Invalid build code".into());
        }
        Ok((paths as u64, star_mf(data.get("stats").unwrap_or(&Value::Null))))
    })
}
