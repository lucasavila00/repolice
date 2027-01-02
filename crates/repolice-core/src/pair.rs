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

/// The start of the name of a group of packages.
pub(crate) const GROUP: &str = "group:";

/// What one task looks at: a package, or a group of small ones.
#[derive(Clone)]
pub struct Unit {
    /// The path of the package, or `group:` and the name of the group.
    pub name: String,
    /// The packages.
    pub folders: Vec<Package>,
}

/// The path of a file from the root of the repository. `package` is the name of a unit. A file of a group has this path already.
pub fn path_of(package: &str, file: &str) -> String {
    if package == "." || package.starts_with(GROUP) {
        file.to_owned()
    } else {
        format!("{package}/{file}")
    }
}

/// A rule and a unit. Its text is `<path of the package>/<name of the rule>`.
pub struct Pair {
    /// The package, or the group.
    pub package: Unit,
    /// The name of the file of the rule, with no `.md`.
    pub rule: String,
}

impl Display for Pair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.package.name, self.rule)
    }
}

/// A pair with its hashes of git: with the same hashes, the same check is not necessary again.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The name of the rule: that of its file in `repolice/rules`, with no `.md`.
    pub rule: String,
    /// The path of the package, or the name of a group of packages.
    pub package: String,
    /// The hash of the file of the rule.
    pub rule_hash: String,
    /// The hash of the folder of the package. Of a group, those of all its packages.
    pub package_hash: String,
    /// Only of a group: the paths of its packages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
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
