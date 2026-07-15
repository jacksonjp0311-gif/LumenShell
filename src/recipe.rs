//! Recipes — named multi-step evolutions of the system.
//!
//! Compresses repeated work into one command: `recipe run ship`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;
use crate::value::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recipe {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Ordered shell lines to execute.
    pub steps: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RecipeBook {
    pub recipes: Vec<Recipe>,
}

impl RecipeBook {
    pub fn dir() -> LumenResult<PathBuf> {
        Ok(Config::data_dir()?.join("recipes"))
    }

    pub fn ensure_dir() -> LumenResult<PathBuf> {
        let d = Self::dir()?;
        fs::create_dir_all(&d)?;
        // Seed example recipe once.
        let example = d.join("pulse-check.json");
        if !example.exists() {
            let r = Recipe {
                name: "pulse-check".into(),
                description: "Quick living-system health check".into(),
                steps: vec!["mesh".into(), "pulse".into(), "perm".into()],
                tags: vec!["health".into(), "system".into()],
            };
            let raw =
                serde_json::to_string_pretty(&r).map_err(|e| LumenError::Other(e.to_string()))?;
            fs::write(example, raw)?;
        }
        let evolve = d.join("evolve-snapshot.json");
        if !evolve.exists() {
            let r = Recipe {
                name: "evolve-snapshot".into(),
                description: "Capture context pack for AI/human evolution work".into(),
                steps: vec!["ctx export".into(), "inventory".into(), "recall".into()],
                tags: vec!["evolve".into(), "context".into()],
            };
            let raw =
                serde_json::to_string_pretty(&r).map_err(|e| LumenError::Other(e.to_string()))?;
            fs::write(evolve, raw)?;
        }
        // M4 daily self-evolve loop (no secrets; skip forge for safety)
        let m4 = d.join("self-evolve-m4.json");
        if !m4.exists() {
            let r = Recipe {
                name: "self-evolve-m4".into(),
                description: "M4 daily driver: board → eval → scout flow → metrics".into(),
                steps: vec![
                    "drive".into(),
                    "flow eval".into(),
                    "flow --skip-forge --no-verify evolve LumenShell mesh safely".into(),
                    "flow metrics".into(),
                    "align".into(),
                    "pulse".into(),
                ],
                tags: vec!["m4".into(), "evolve".into(), "daily".into(), "flow".into()],
            };
            let raw =
                serde_json::to_string_pretty(&r).map_err(|e| LumenError::Other(e.to_string()))?;
            fs::write(m4, raw)?;
        }
        let h3 = d.join("quest-cycle-h3.json");
        if !h3.exists() {
            let r = Recipe {
                name: "quest-cycle-h3".into(),
                description: "H3: ensure quest exists then one experiment cycle + measure".into(),
                steps: vec![
                    "quest status".into(),
                    "quest cycle".into(),
                    "quest measure".into(),
                    "pulse".into(),
                ],
                tags: vec!["h3".into(), "quest".into(), "research".into()],
            };
            let raw =
                serde_json::to_string_pretty(&r).map_err(|e| LumenError::Other(e.to_string()))?;
            fs::write(h3, raw)?;
        }
        Ok(d)
    }

    pub fn load() -> LumenResult<Self> {
        let d = Self::ensure_dir()?;
        let mut recipes = Vec::new();
        if let Ok(rd) = fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(r) = serde_json::from_str::<Recipe>(&raw) {
                        if !r.name.is_empty() && !r.steps.is_empty() {
                            recipes.push(r);
                        }
                    }
                }
            }
        }
        recipes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Self { recipes })
    }

    pub fn names(&self) -> Vec<String> {
        self.recipes.iter().map(|r| r.name.clone()).collect()
    }

    pub fn get(&self, name: &str) -> Option<&Recipe> {
        self.recipes.iter().find(|r| r.name == name)
    }

    pub fn save_recipe(&mut self, recipe: Recipe) -> LumenResult<()> {
        let d = Self::ensure_dir()?;
        let path = d.join(format!("{}.json", sanitize(&recipe.name)));
        let raw =
            serde_json::to_string_pretty(&recipe).map_err(|e| LumenError::Other(e.to_string()))?;
        fs::write(path, raw)?;
        // reload local cache entry
        if let Some(existing) = self.recipes.iter_mut().find(|r| r.name == recipe.name) {
            *existing = recipe;
        } else {
            self.recipes.push(recipe);
            self.recipes.sort_by(|a, b| a.name.cmp(&b.name));
        }
        Ok(())
    }

    pub fn delete(&mut self, name: &str) -> LumenResult<bool> {
        let d = Self::dir()?;
        let path = d.join(format!("{}.json", sanitize(name)));
        let existed = path.exists();
        if existed {
            fs::remove_file(path)?;
        }
        self.recipes.retain(|r| r.name != name);
        Ok(existed)
    }

    pub fn as_table(&self) -> Value {
        let rows: Vec<Vec<String>> = self
            .recipes
            .iter()
            .map(|r| {
                vec![
                    r.name.clone(),
                    r.steps.len().to_string(),
                    if r.description.is_empty() {
                        r.tags.join(",")
                    } else {
                        r.description.clone()
                    },
                ]
            })
            .collect();
        Value::table(vec!["name".into(), "steps".into(), "about".into()], rows)
    }

    pub fn print_list(&self) {
        if self.recipes.is_empty() {
            println!("{}", LumenTheme::muted().paint("(no recipes)"));
            return;
        }
        for r in &self.recipes {
            println!(
                "  {}  {}  {}",
                LumenTheme::accent().paint(format!("{:<18}", r.name)),
                LumenTheme::muted().paint(format!("{} steps", r.steps.len())),
                LumenTheme::body().paint(if r.description.is_empty() {
                    r.tags.join(",")
                } else {
                    r.description.clone()
                })
            );
        }
    }
}

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
