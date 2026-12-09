//! Parse a codex once, then localize the result for any number of languages.

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use serde_json::{Map, Value};

use super::cache::Dataset;
use super::prefab_ally::{load_language_map, resolve_localized_value, GameFiles, LanguageMap};

/// A parsed codex, ready to be turned into a dataset for one language.
pub trait Localize: Send + Sync {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset>;
}

/// Every string of `languages/<locale>`; empty when the install has no such locale.
pub fn load_language(game_path: &Path, locale: &str) -> Result<Arc<LanguageMap>> {
    load_language_map(&GameFiles::open(game_path), locale)
}

/// A localized string: the key's value, else `fallback`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text {
    pub key: String,
    pub fallback: String,
}

impl Text {
    pub fn new(key: impl Into<String>, fallback: impl Into<String>) -> Self {
        Text { key: key.into(), fallback: fallback.into() }
    }

    pub fn resolve(&self, language: &LanguageMap) -> String {
        match resolve_localized_value(language, &self.key) {
            v if v.is_empty() => self.fallback.clone(),
            v => v,
        }
    }

    /// [`Text::resolve`], else `outer` when that comes out empty.
    pub fn resolve_or(&self, language: &LanguageMap, outer: impl FnOnce() -> String) -> String {
        match self.resolve(language) {
            v if v.is_empty() => outer(),
            v => v,
        }
    }
}

/// A row whose `name` and `desc` fields are filled in per language.
#[derive(Debug, Clone)]
pub struct Row {
    pub id: String,
    pub fields: Map<String, Value>,
    pub name: Text,
    pub desc: Text,
}

impl Row {
    /// `fields` must already hold `name` and `desc` (in their output position).
    pub fn new(id: String, fields: Value, name: Text, desc: Text) -> Self {
        let Value::Object(fields) = fields else { unreachable!() };
        Row { id, fields, name, desc }
    }

    pub fn localize(&self, language: &LanguageMap) -> Map<String, Value> {
        let mut fields = self.fields.clone();
        fields.insert("name".into(), Value::String(self.name.resolve(language)));
        fields.insert("desc".into(), Value::String(self.desc.resolve(language)));
        fields
    }
}
