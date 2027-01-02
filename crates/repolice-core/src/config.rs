//! `repolice.json`: which packages repolice looks at.
use std::collections::BTreeMap;

use serde::Deserialize;

use crate::pair::{GROUP, Package, Unit};

/// The file `repolice.json`, at the root of the repository.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The manifests of the root whose workspace members are the packages.
    pub workspaces: Vec<Workspace>,
    /// The packages that no rule looks at.
    exclude: Vec<Package>,
    /// Small packages that one task looks at together, by the name of their group.
    #[serde(default, rename = "work-groups")]
    groups: BTreeMap<String, Vec<Package>>,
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

    /// What the rules look at: each group, and each other one of the workspace members `members` that is not excluded.
    pub fn units(&self, mut members: Vec<Package>) -> Result<Vec<Unit>, String> {
        if let Some(package) = self.exclude.iter().find(|package| !members.contains(package)) {
            return Err(format!(
                "repolice.json excludes `{package}`, but no workspace member has this path. Correct it or delete it."
            ));
        }
        members.retain(|member| !self.exclude.contains(member));
        members.sort();
        members.dedup();
        let mut units = Vec::new();
        for (name, packages) in &self.groups {
            if packages.len() < 2 {
                return Err(format!(
                    "The group `{name}` of repolice.json needs two packages or more."
                ));
            }
            let mut folders = packages.clone();
            folders.sort();
            for package in &folders {
                // It goes away, so a second group cannot have it.
                let at = members.iter().position(|member| member == package).ok_or(format!(
                    "The group `{name}` of repolice.json has `{package}`, which is no workspace member, or is excluded, or is in a \
                     group already. Correct it or delete it."
                ))?;
                members.remove(at);
            }
            units.push(Unit { name: format!("{GROUP}{name}"), folders });
        }
        units.extend(
            members.into_iter().map(|one| Unit { name: one.0.clone(), folders: vec![one] }),
        );
        Ok(units)
    }
}
