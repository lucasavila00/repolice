//! A pair is one rule and one package, the unit of the work.
use std::fmt::{self, Display};
use std::slice::from_ref;

use serde::{Deserialize, Serialize};

/// A package: the path of a workspace member, from the root of the repository.
#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
pub struct Package(pub String);

impl Display for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One side of a check: a rule or a package, or a batch of them.
#[derive(Clone)]
pub struct Unit {
    /// The name of the rule or the path of the package. Of a batch, `batch:` and its name.
    pub name: String,
    /// The rules or the packages.
    pub parts: Vec<String>,
}

/// The two sides of a check.
pub struct Pair {
    /// The rule, or the batch of rules.
    pub rule: Unit,
    /// The package, or the batch of packages.
    pub package: Unit,
}

/// A pair with its hashes of git: with the same hashes, the same check is not necessary again.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The name of the rule, which is that of its file in `repolice/rules` with no `.md`, or of a batch of rules.
    pub rule: String,
    /// The path of the package, or the name of a batch of packages.
    pub package: String,
    /// The hash of the file of the rule. Of a batch, those of all its rules.
    pub rule_hash: String,
    /// The hash of the folder of the package. Of a batch, those of all its packages.
    pub package_hash: String,
    /// Only of a batch of rules: their names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Only of a batch of packages: their paths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<String>,
}

impl Check {
    /// Its rules: one, or those of the batch.
    pub fn all_rules(&self) -> &[String] {
        if self.rules.is_empty() { from_ref(&self.rule) } else { &self.rules }
    }

    /// Its packages: one, or those of the batch.
    pub fn all_packages(&self) -> &[String] {
        if self.packages.is_empty() { from_ref(&self.package) } else { &self.packages }
    }
}

/// The checks of a commit.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Checks {
    /// The full id of the commit.
    pub commit: String,
    /// One for each pair.
    pub checks: Vec<Check>,
}

/// What `repolice push` sends to the server.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Push {
    /// A package that did not change for these hours gets a look at all its code, when its last look was only about a change.
    pub full_after_hours: u16,
    /// All the checks of the commit.
    pub checks: Checks,
}
