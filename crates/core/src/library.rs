//! The names, options and defaults of the film language, read from `library.json`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

/// The library as text. The script engine reads the same text.
pub const LIBRARY: &str = include_str!("library.json");

/// Everything a film script can use.
pub static LIB: LazyLock<Library> = LazyLock::new(|| serde_json::from_str(LIBRARY).expect("library.json is part of the program and has a test"));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    pub film: Entry,
    pub common: Options,
    pub mask: Options,
    pub layers: Ordered<Entry>,
    pub hit: Options,
    pub effects: Ordered<Entry>,
    pub looks: Ordered<Look>,
    pub eases: Vec<String>,
    pub tools: Ordered<Tool>,
    pub audio: Options,
    pub duck: Options,
    #[serde(rename = "soundEffects")]
    pub sound_effects: Ordered<Entry>,
}

pub type Options = Ordered<Opt>;

/// A JSON object that keeps its order.
#[derive(Debug, Clone)]
pub struct Ordered<T>(pub Vec<(String, T)>);

impl<T> Ordered<T> {
    pub fn get(&self, name: &str) -> Option<&T> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &T)> {
        self.0.iter().map(|(n, v)| (n.as_str(), v))
    }
}

impl<T> Default for Ordered<T> {
    fn default() -> Self {
        Self(vec![])
    }
}

impl<T: Serialize> Serialize for Ordered<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.0.iter().map(|(k, v)| (k, v)))
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Ordered<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visit<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Visit<T> {
            type Value = Ordered<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut out = vec![];
                while let Some(pair) = map.next_entry()? {
                    out.push(pair);
                }
                Ok(Ordered(out))
            }
        }
        d.deserialize_map(Visit(std::marker::PhantomData))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub about: String,
    /// The option that can come first, without its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main: Option<String>,
    /// A working example.
    pub snippet: String,
    pub options: Options,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Opt {
    #[serde(rename = "type")]
    pub kind: String,
    pub default: Value,
    pub about: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The option cannot change over time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Look {
    pub about: String,
    pub grade: BTreeMap<String, Value>,
    pub vignette: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub about: String,
    pub snippet: String,
}

impl Library {
    /// What a function of the language is for.
    pub fn about(&self, name: &str) -> Option<&str> {
        let entry = self
            .layers
            .get(name)
            .or_else(|| self.effects.get(name))
            .or_else(|| self.sound_effects.get(name))
            .or_else(|| (name == "film").then_some(&self.film));
        entry.map(|e| e.about.as_str()).or_else(|| self.tools.get(name).map(|t| t.about.as_str()))
    }

    /// Whether the language already has a function with this name.
    pub fn is_function(&self, name: &str) -> bool {
        self.about(name).is_some() || matches!(name, "json" | "ease" | "clamp" | "mix" | "random" | "noise")
    }

    /// The options of a function, its own first and the shared ones after them.
    pub fn options(&self, name: &str) -> Option<Vec<(&str, &Opt)>> {
        fn join(own: &'static Options, shared: &'static Options) -> Vec<(&'static str, &'static Opt)> {
            own.iter().chain(shared.iter()).collect()
        }
        let lib: &'static Library = &LIB;
        match name {
            "film" => Some(lib.film.options.iter().collect()),
            "audio" => Some(lib.audio.iter().collect()),
            _ => lib
                .layers
                .get(name)
                .map(|l| join(&l.options, &lib.common))
                .or_else(|| lib.effects.get(name).map(|e| join(&e.options, &lib.hit)))
                .or_else(|| lib.sound_effects.get(name).map(|e| e.options.iter().collect())),
        }
    }
}
