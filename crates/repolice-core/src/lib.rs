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
//! | `Package` and `Pair` | A package is the path of a workspace member. A pair is a rule and a package |
//! | `Batching` | Which pairs an AI does together. Each one is a check of its own |
//! | `Check` and `Checks` | A pair with its hashes of git, and all those of a commit |
//! | `Push` | What `repolice push` sends to the server: the checks, and when a full look is due |
mod config;
mod pair;

pub use config::{Batching, Config, Workspace};
pub use pair::{Check, Checks, Package, Pair, Push};
