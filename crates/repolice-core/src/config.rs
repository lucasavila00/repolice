//! `repolice.json`: which packages repolice looks at.
use std::collections::BTreeMap;

use serde::Deserialize;

use crate::pair::{Package, Unit};

/// The file `repolice.json`, at the root of the repository.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The manifests of the root whose workspace members are the packages.
    pub workspaces: Vec<Workspace>,
    /// The packages that no rule looks at.
    exclude: Vec<Package>,
    /// What one task looks at together.
    #[serde(default, rename = "work-groups")]
    groups: Groups,
}

/// The groups, by their name. The two parts are the two sides of a check.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Groups {
    /// Small packages.
    packages: BTreeMap<String, Vec<String>>,
    /// Rules with questions that are near to each other.
    rules: BTreeMap<String, Vec<String>>,
}

/// A manifest of the root that has workspace members.
#[derive(Clone, Copy, Deserialize)]
pub enum Workspace {
    /// The workspace of cargo.
    #[serde(rename = "Cargo.toml")]
    Cargo,
    /// The workspace of pnpm.
    #[serde(rename = "package.json")]
    Pnpm,
}

impl Config {
    /// Reads the text of `repolice.json`.
    pub fn parse(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| format!("repolice.json is wrong: {error}."))
    }

    /// What the rules look at: each group of packages, and each other one of the workspace members `members` that is not excluded.
    pub fn packages(&self, mut members: Vec<Package>) -> Result<Vec<Unit>, String> {
        if let Some(package) = self.exclude.iter().find(|package| !members.contains(package)) {
            return Err(format!(
                "repolice.json excludes `{package}`, but no workspace member has this path. Correct it or delete it."
            ));
        }
        members.retain(|member| !self.exclude.contains(member));
        members.sort();
        members.dedup();
        units(&self.groups.packages, members.into_iter().map(|member| member.0).collect())
    }

    /// Each group of rules, and each other one of `rules`.
    pub fn rules(&self, rules: Vec<String>) -> Result<Vec<Unit>, String> {
        units(&self.groups.rules, rules)
    }
}

/// Each group, and each one of `all` that is in none.
fn units(
    groups: &BTreeMap<String, Vec<String>>,
    mut all: Vec<String>,
) -> Result<Vec<Unit>, String> {
    let mut units = Vec::new();
    for (name, parts) in groups {
        if parts.len() < 2 {
            return Err(format!("The group `{name}` of repolice.json needs two parts or more."));
        }
        let mut parts = parts.clone();
        parts.sort();
        for part in &parts {
            // It goes away, so a second group cannot have it.
            let at = all.iter().position(|one| one == part).ok_or(format!(
                "The group `{name}` of repolice.json has `{part}`, which is not there, or is excluded, or is in a group already. \
                 Correct it or delete it."
            ))?;
            all.remove(at);
        }
        units.push(Unit { name: format!("group:{name}"), parts });
    }
    units.extend(all.into_iter().map(|one| Unit { name: one.clone(), parts: vec![one] }));
    Ok(units)
}
