//! A pair is one rule and one package, the unit of the work.
use std::collections::BTreeMap;
use std::fmt::{self, Display};

use serde::{Deserialize, Serialize};

use crate::config::Batching;

/// A package: the path of a workspace member, from the root of the repository.
#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
pub struct Package(pub String);

impl Display for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A rule and a package.
pub struct Pair {
    /// The name of the rule.
    pub rule: String,
    /// The package.
    pub package: Package,
}

/// A pair with its hashes of git: with the same hashes, the same check is not necessary again.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The name of the rule, which is that of its file in `repolice/rules` with no `.md`.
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
    /// If a change of only tests needs no new look.
    pub skip_test_changes: bool,
    /// The hash of each package without its tests, by its path. It is there with each value of `skip_test_changes`, so
    /// a push with one value does not change what one with the other value compares.
    pub product_hashes: BTreeMap<String, String>,
    /// Which checks an AI does together.
    pub batching: Batching,
    /// All the checks of the commit.
    pub checks: Checks,
}
