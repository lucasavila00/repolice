//! # What it is
//!
//! The words that the parts of repolice share: a rule, a package, and a check of one rule against one package.
//!
//! # What it refuses
//!
//! - **Files, git, cargo and pnpm.** `repolice-git` reads them.
//! - **What a task is.** `repolice-server` says what an AI gets and how it answers.
//!
//! # What it exports
//!
//! | Concept | Why it is here |
//! | --- | --- |
//! | `Config` and `Workspace`: the file `repolice.json` | It says which workspace members the rules look at |
//! | `Package`, `Unit` and `Pair` | A package is the path of a workspace member. A unit is a rule or a package, or a group of them. A pair is the two sides of a check: a unit of rules and a unit of packages |
//! | `Check` and `Checks` | A pair with its hashes of git, and all those of a commit |
//! | `Push` | What `repolice push` sends to the server: the checks, and when a full look is due |
mod config;
mod pair;

pub use config::{Config, Workspace};
pub use pair::{Check, Checks, Package, Pair, Push, Unit};
