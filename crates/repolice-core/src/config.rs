//! `repolice.json`: which packages repolice looks at.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::pair::Package;

/// The file `repolice.json`, at the root of the repository.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The manifests of the root whose workspace members are the packages.
    pub workspaces: Vec<Workspace>,
    /// The packages that no rule looks at.
    exclude: Vec<Package>,
    /// What an AI does together.
    #[serde(default)]
    pub batching: Batching,
}

/// The batches, by their name. They only say which checks an AI gets together: each rule and package is still a check of its own.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Batching {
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

    /// What the rules look at: the workspace members `members` that are not excluded.
    pub fn packages(&self, mut members: Vec<Package>) -> Result<Vec<Package>, String> {
        if let Some(package) = self.exclude.iter().find(|package| !members.contains(package)) {
            return Err(format!(
                "repolice.json excludes `{package}`, but no workspace member has this path. Correct it or delete it."
            ));
        }
        members.retain(|member| !self.exclude.contains(member));
        members.sort();
        members.dedup();
        check_parts(&self.batching.packages, members.iter().map(|member| &*member.0).collect())?;
        Ok(members)
    }

    /// Stops when a batch has a rule that is not one of `rules`.
    pub fn check_rules(&self, rules: &[String]) -> Result<(), String> {
        check_parts(&self.batching.rules, rules.iter().map(String::as_str).collect())
    }
}

impl Batching {
    /// The batch of a check. The checks with the same one are for one AI. A check that is in none has one of its own.
    pub fn of(&self, rule: &str, package: &str) -> String {
        format!("{} {}", batch(&self.rules, rule), self.of_package(package))
    }

    /// The batch of a package, or its path when it is in none.
    pub fn of_package(&self, package: &str) -> String {
        batch(&self.packages, package)
    }
}

fn batch(batches: &BTreeMap<String, Vec<String>>, part: &str) -> String {
    let has = |(_, parts): &(&String, &Vec<String>)| parts.iter().any(|one| one == part);
    batches.iter().find(has).map_or(part.to_owned(), |(name, _)| format!("batch:{name}"))
}

/// Stops when a batch has a part that is not in `all`, or that another batch has.
fn check_parts(batches: &BTreeMap<String, Vec<String>>, mut all: Vec<&str>) -> Result<(), String> {
    for (name, parts) in batches {
        if parts.len() < 2 {
            return Err(format!("The batch `{name}` of repolice.json needs two parts or more."));
        }
        for part in parts {
            // It goes away, so a second batch cannot have it.
            let at = all.iter().position(|one| one == part).ok_or(format!(
                "The batch `{name}` of repolice.json has `{part}`, which is not there, or is excluded, or is in a batch already. \
                 Correct it or delete it."
            ))?;
            all.remove(at);
        }
    }
    Ok(())
}
