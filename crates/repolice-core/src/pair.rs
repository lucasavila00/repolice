//! A pair is one rule and one package, the unit of the work.
use std::fmt::{self, Display};

use serde::{Deserialize, Serialize};

/// A package: the path of a workspace member, from the root of the repository.
#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
pub struct Package(pub String);

impl Display for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A rule and a package. Its text is `<path of the package>/<name of the rule>`.
pub struct Pair {
    /// The package.
    pub package: Package,
    /// The name of the file of the rule, with no `.md`.
    pub rule: String,
}

impl Display for Pair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.package, self.rule)
    }
}

/// A pair with its hashes of git: with the same hashes, the same check is not necessary again.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The name of the rule: that of its file in `repolice/rules`, with no `.md`.
    pub rule: String,
    /// The path of the package.
    pub package: String,
    /// The hash of the file of the rule.
    pub rule_hash: String,
    /// The hash of the folder of the package.
    pub package_hash: String,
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
