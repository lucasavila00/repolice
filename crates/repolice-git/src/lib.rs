//! # What it is
//!
//! A checkout of a repository that uses repolice: what git, cargo and pnpm say about its rules and its packages.
//!
//! # What it refuses
//!
//! - **The server and the network.** The caller sends the checks, or adds them to its queue: `repolice push` is one caller, and the
//!   worker next to the server is another, later.
//! - **A decision.** `repolice-core` has the words, and `repolice-server` has the tasks.
//!
//! # What it exports
//!
//! | `Repo` | What it does |
//! | --- | --- |
//! | `open` | It finds the packages of the checkout at a folder |
//! | `checks` | It gives each rule and package of the last commit, with their hashes of git |
//! | `product_hashes` | It gives the hash of each package without its tests: the test files, and the inline tests of Rust |
//! | `pairs` | It gives each rule and package |
//! | `batching` | It says which checks an AI does together |
//! | `sizes` | It gives each package or batch of packages, with its number of lines |
//! | `check_pushed` | It stops when no remote has the last commit: who does a check must be able to read it |

mod tests_of;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use repolice_core::{Batching, Check, Checks, Config, Package, Pair, Workspace};
use serde::Deserialize;

use crate::tests_of::{is_test, without_tests};

const RULES: &str = "repolice/rules";

/// A git repository with a `repolice.json`.
pub struct Repo {
    root: PathBuf,
    config: Config,
    packages: Vec<Package>,
}

/// The answer of `cargo metadata`, only what repolice reads.
#[derive(Deserialize)]
struct CargoMetadata {
    packages: Vec<CargoPackage>,
}

#[derive(Deserialize)]
struct CargoPackage {
    manifest_path: PathBuf,
}

/// A line of `pnpm list`, only what repolice reads.
#[derive(Deserialize)]
struct PnpmPackage {
    path: PathBuf,
}

impl Repo {
    /// The repository that has `folder`.
    pub fn open(folder: &Path) -> Result<Self, String> {
        let root = PathBuf::from(run(folder, "git", &["rev-parse", "--show-toplevel"])?.trim_end());
        let config = fs::read_to_string(root.join("repolice.json")).map_err(|error| {
            format!("Cannot read repolice.json at the root of the repository: {error}.")
        })?;
        let config = Config::parse(&config)?;
        let mut members = Vec::new();
        for workspace in &config.workspaces {
            members.extend(workspace_members(&root, *workspace)?);
        }
        Ok(Self { packages: config.packages(members)?, config, root })
    }

    /// All the checks of the last commit.
    pub fn checks(&self) -> Result<Checks, String> {
        self.check_committed()?;
        let checks = self.pairs()?.iter().map(|pair| self.check(pair)).collect::<Result<_, _>>()?;
        let commit = self.git(&["rev-parse", "HEAD"])?.trim_end().to_owned();
        Ok(Checks { commit, checks })
    }

    /// A pair with the hashes that git has for it in the last commit.
    fn check(&self, Pair { rule, package }: &Pair) -> Result<Check, String> {
        Ok(Check {
            rule_hash: self.hash(&rule_path(rule))?,
            package_hash: self.hash(&package.0)?,
            rule: rule.clone(),
            package: package.0.clone(),
        })
    }

    /// Which checks an AI does together.
    pub fn batching(&self) -> &Batching {
        &self.config.batching
    }

    /// The hash of each package without its tests, by its path. Call it after `checks`, which stops when the files are not those of the
    /// last commit.
    pub fn product_hashes(&self) -> Result<BTreeMap<String, String>, String> {
        self.packages
            .iter()
            .map(|Package(one)| Ok((one.clone(), self.product_hash(one)?)))
            .collect()
    }

    /// The hash of the list of the files of a package, without its tests.
    fn product_hash(&self, package: &str) -> Result<String, String> {
        let mut list = String::new();
        // Each one is `<mode> <type> <hash>\t<path>`.
        for line in
            self.git(&["ls-tree", "-r", "-z", &format!("HEAD:{package}")])?.split_terminator('\0')
        {
            let (data, path) =
                line.split_once('\t').ok_or("git ls-tree gave a line with no path.")?;
            if is_test(path) {
                continue;
            }
            let text = if path.ends_with(".rs") {
                fs::read_to_string(self.root.join(package).join(path)).ok()
            } else {
                None
            };
            match text.as_deref().and_then(without_tests) {
                // The hash that git has for this text: a file is the same before its first test comes.
                Some(product) => {
                    let (kind, _) =
                        data.rsplit_once(' ').ok_or("git ls-tree gave a line with no hash.")?;
                    list += &format!("{kind} {}\t{path}\n", self.hash_text(&product)?);
                }
                None => list += &format!("{line}\n"),
            }
        }
        self.hash_text(&list)
    }

    /// The hash that git gives to a file with this text.
    fn hash_text(&self, text: &str) -> Result<String, String> {
        let failed = |error: std::io::Error| format!("Cannot run git hash-object: {error}.");
        let mut git = Command::new("git")
            .args(["hash-object", "--stdin"])
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        // It goes away at the end of the line, so git sees the end of the text.
        git.stdin.take().ok_or("git has no input.")?.write_all(text.as_bytes()).map_err(failed)?;
        let output = git.wait_with_output().map_err(failed)?;
        if !output.status.success() {
            return Err("git hash-object failed.".to_owned());
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim_end().to_owned())
    }

    /// Each package or batch of packages, and how many lines its files have: those that git knows and that are text.
    pub fn sizes(&self) -> Result<BTreeMap<String, usize>, String> {
        let mut sizes = BTreeMap::new();
        for Package(package) in &self.packages {
            let files = self.git(&["ls-files", "-z", "--", package])?;
            // A link or a file that is deleted here has no text.
            let texts = files
                .split_terminator('\0')
                .filter_map(|file| fs::read_to_string(self.root.join(file)).ok());
            *sizes.entry(self.config.batching.of_package(package)).or_default() +=
                texts.map(|text| text.lines().count()).sum::<usize>();
        }
        Ok(sizes)
    }

    /// Stops when no branch of a remote has the last commit.
    pub fn check_pushed(&self) -> Result<(), String> {
        match self.git(&["for-each-ref", "--contains", "HEAD", "refs/remotes"])?.as_str() {
            "" => {
                Err("The last commit is only on this computer. Push it with git first.".to_owned())
            }
            _ => Ok(()),
        }
    }

    /// Each pair, in the order of the packages and then of the rules.
    pub fn pairs(&self) -> Result<Vec<Pair>, String> {
        let files = self.git(&["ls-tree", "-z", "--name-only", &format!("HEAD:{RULES}")])?;
        let mut rules = Vec::new();
        for file in files.split_terminator('\0') {
            let rule = file
                .strip_suffix(".md")
                .ok_or(format!("{RULES}/{file} is not a rule: a rule is a .md file."))?;
            rules.push(rule.to_owned());
        }
        self.config.check_rules(&rules)?;
        let of_package = |package: &Package| {
            let pair = |rule: &String| Pair { package: package.clone(), rule: rule.clone() };
            rules.iter().map(pair).collect::<Vec<_>>()
        };
        Ok(self.packages.iter().flat_map(of_package).collect())
    }

    /// Stops when the rules or the packages are not as in the last commit: the hashes are those of git.
    fn check_committed(&self) -> Result<(), String> {
        let mut args = vec!["status", "--porcelain", "--", RULES];
        args.extend(self.packages.iter().map(|package| &*package.0));
        match self.git(&args)?.trim_end() {
            "" => Ok(()),
            changes => Err(format!(
                "The rules or the packages have changes. Commit them first:\n{changes}"
            )),
        }
    }

    /// The hash that git has for a path of the last commit.
    fn hash(&self, path: &str) -> Result<String, String> {
        Ok(self.git(&["rev-parse", "--verify", &format!("HEAD:{path}")])?.trim_end().to_owned())
    }

    fn git(&self, args: &[&str]) -> Result<String, String> {
        run(&self.root, "git", args)
    }
}

/// The path of the file of a rule.
fn rule_path(rule: &str) -> String {
    format!("{RULES}/{rule}.md")
}

/// The members of a workspace, as its own tool gives them. The package of the root is not one of them.
fn workspace_members(root: &Path, workspace: Workspace) -> Result<Vec<Package>, String> {
    let (manifest, folders) = match workspace {
        Workspace::Cargo => ("Cargo.toml", cargo_members(root)?),
        Workspace::Pnpm => ("package.json", pnpm_members(root)?),
    };
    let mut members = Vec::new();
    for folder in folders.iter().filter(|folder| *folder != root) {
        let path = folder.strip_prefix(root).ok().and_then(Path::to_str);
        let path = path.ok_or(format!(
            "The workspace member {} is not in the repository.",
            folder.display()
        ))?;
        members.push(Package(path.to_owned()));
    }
    if members.is_empty() {
        Err(format!("{manifest} has no workspace member."))
    } else {
        Ok(members)
    }
}

fn cargo_members(root: &Path) -> Result<Vec<PathBuf>, String> {
    let args = ["metadata", "--no-deps", "--format-version", "1", "--manifest-path", "Cargo.toml"];
    let metadata: CargoMetadata = serde_json::from_str(&run(root, "cargo", &args)?)
        .map_err(|error| format!("Cannot read the answer of cargo metadata: {error}."))?;
    let folder = |package: &CargoPackage| package.manifest_path.parent().map(Path::to_owned);
    Ok(metadata.packages.iter().filter_map(folder).collect())
}

fn pnpm_members(root: &Path) -> Result<Vec<PathBuf>, String> {
    if !root.join("package.json").exists() {
        return Err(
            "repolice.json names package.json, but the root of the repository has no such file."
                .to_owned(),
        );
    }
    let packages: Vec<PnpmPackage> =
        serde_json::from_str(&run(root, "pnpm", &["list", "-r", "--depth", "-1", "--json"])?)
            .map_err(|error| format!("Cannot read the answer of pnpm list: {error}."))?;
    Ok(packages.into_iter().map(|package| package.path).collect())
}

/// What a program prints. When it fails, the error has its output.
fn run(folder: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(folder)
        .output()
        .map_err(|error| format!("Cannot start {program}: {error}."))?;
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        return Ok(printed);
    }
    let errors = String::from_utf8_lossy(&output.stderr);
    Err(format!("{program} {} failed:\n{printed}{errors}", args.join(" ")).trim_end().to_owned())
}
