use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, fs, path::Path};

pub use crate::pool::LIMIT;
const LEVELS: [&str; 6] = ["low", "medium", "high", "xhigh", "max", "ultra"];
const DEFAULT_MODELS: [&str; 9] = [
    "gpt-6.3-astra",
    "gpt-6.2-astra",
    "gpt-6.2-sol",
    "gpt-6.1-terra",
    "gpt-6.1-sol",
    "gpt-6-astra",
    "gpt-6-sol",
    "gpt-6-luna",
    "gpt-5.6-luna",
];

#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Choice {
    pub model: String,
    pub effort: String,
}
#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Profile {
    pub automatic: bool,
    pub roles: Vec<Choice>,
    #[serde(default)]
    pub auto_size: bool,
    #[serde(default = "one")]
    pub max_concurrent: usize,
}
fn one() -> usize {
    1
}

#[derive(Clone, Debug)]
pub struct Model {
    pub id: String,
    pub levels: Vec<String>,
}
impl Model {
    pub fn label(&self) -> String {
        if let Some((version, suffix)) =
            self.id.strip_prefix("gpt-").and_then(|s| s.split_once('-'))
            && !version.is_empty()
            && version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && let Some(first) = suffix.chars().next().filter(char::is_ascii_lowercase)
        {
            return format!(
                "GPT-{version} {}{}",
                first.to_ascii_uppercase(),
                &suffix[1..]
            );
        }
        self.id.clone()
    }
}
#[derive(Debug, Clone)]
pub struct Catalog {
    pub models: Vec<Model>,
    pub from_cache: bool,
}
impl Catalog {
    pub fn fallback() -> Self {
        let models = DEFAULT_MODELS
            .iter()
            .map(|id| {
                let end = if id.ends_with("-luna") { 5 } else { 6 };
                Model {
                    id: id.to_string(),
                    levels: LEVELS[..end].iter().map(|v| v.to_string()).collect(),
                }
            })
            .collect();
        Self {
            models,
            from_cache: false,
        }
    }
    pub fn read(home: &Path) -> Self {
        let path = home.join("models_cache.json");
        Self::parse(&path).unwrap_or_else(|| {
            if path.is_file() {
                crate::log_event("WARN", "Catalog", "Model catalog unavailable or invalid");
            }
            Self::fallback()
        })
    }
    fn parse(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 16_777_216 {
            return None;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return None;
            }
        }
        let data = fs::read(path).ok()?;
        let root: Value = serde_json::from_slice(&data).ok()?;
        let mut seen = HashSet::new();
        let mut models = vec![];
        for item in root.get("models")?.as_array()? {
            let visibility = item.get("visibility")?;
            if visibility.is_null() {
                continue;
            }
            if visibility.as_str()? != "list" {
                continue;
            }
            let id = item.get("slug")?;
            if id.is_null() {
                continue;
            }
            let id = id.as_str()?;
            if !(1..=80).contains(&id.len())
                || !id.as_bytes()[0].is_ascii_alphanumeric()
                || !id
                    .bytes()
                    .all(|v| v.is_ascii_alphanumeric() || b"._-".contains(&v))
            {
                continue;
            }
            let mut mask = [false; 6];
            for offered in item.get("supported_reasoning_levels")?.as_array()? {
                let effort = offered.get("effort")?;
                if effort.is_null() {
                    continue;
                }
                let text = effort.as_str()?;
                if let Some(i) = LEVELS.iter().position(|e| *e == text) {
                    mask[i] = true;
                }
            }
            if mask.contains(&true) && seen.insert(id) {
                models.push(Model {
                    id: id.into(),
                    levels: LEVELS
                        .iter()
                        .zip(mask)
                        .filter(|(_, active)| *active)
                        .map(|(s, _)| s.to_string())
                        .collect(),
                });
            }
        }
        (!models.is_empty()).then_some(Self {
            models,
            from_cache: true,
        })
    }
}

impl Profile {
    pub fn count(&self) -> usize {
        self.roles.len().saturating_sub(3)
    }
    pub fn valid_shape(&self) -> bool {
        (1..=LIMIT).contains(&self.count())
            && (1..=self.count()).contains(&self.max_concurrent)
            && self
                .roles
                .iter()
                .all(|c| !c.model.is_empty() && !c.effort.is_empty())
    }
    pub fn defaults(catalog: &Catalog) -> Self {
        let roles = [
            DEFAULT_MODELS[0],
            DEFAULT_MODELS[2],
            DEFAULT_MODELS[7],
            DEFAULT_MODELS[0],
        ]
        .into_iter()
        .map(|preferred| {
            let model = catalog
                .models
                .iter()
                .find(|m| m.id == preferred)
                .unwrap_or(&catalog.models[0]);
            let effort = model
                .levels
                .iter()
                .find(|e| *e == "high")
                .unwrap_or(&model.levels[0]);
            Choice {
                model: model.id.clone(),
                effort: effort.clone(),
            }
        })
        .collect();
        Self {
            automatic: false,
            roles,
            auto_size: false,
            max_concurrent: 1,
        }
    }
    pub fn validate(&self, catalog: &Catalog) -> Result<(), String> {
        if !self.valid_shape() {
            return Err("Check executor count, parallel limit and assignments.".into());
        }
        for (i, c) in self.roles.iter().enumerate() {
            if !catalog
                .models
                .iter()
                .any(|m| m.id == c.model && m.levels.contains(&c.effort))
            {
                return Err(format!(
                    "Select a supported model and effort for {}.",
                    crate::workflow::name(i)
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compatibility() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("models_cache.json");
        fs::write(
            &file,
            r#"{"models":[{"visibility":"list","slug":"gpt-6.2-sol","supported_reasoning_levels":[{"effort":"weird"},{"effort":"high"},{"effort":"low"}]},{"visibility":"list","slug":"x\"y","supported_reasoning_levels":[]},{"visibility":"hidden"}]}"#,
        )?;
        let catalog = Catalog::read(dir.path());
        assert!(catalog.from_cache);
        assert_eq!(catalog.models.len(), 1);
        assert_eq!(catalog.models[0].label(), "GPT-6.2 Sol");
        assert_eq!(catalog.models[0].levels, ["low", "high"]);
        let mut p = Profile::defaults(&catalog);
        assert!(p.validate(&catalog).is_ok());
        p.roles[1].effort = "ultra".into();
        assert!(p.validate(&catalog).is_err());
        fs::write(&file, "{")?;
        assert!(!Catalog::read(dir.path()).from_cache);
        Ok(())
    }
}
