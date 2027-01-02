//! The clone of the repository on this computer. Only this part runs the git of the computer, and only it uses the network for git.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// A bare clone, with the newest commit of the main branch at the start of the program.
pub struct Origin {
    pub folder: PathBuf,
    pub newest: String,
    /// Two fetches at the same time can stop each other.
    fetches: Mutex<()>,
}

impl Origin {
    /// Gets the clone of `url` in `folder`, or brings it up to date.
    pub fn open(url: &str, folder: &Path) -> Result<Self, String> {
        if !folder.join("HEAD").exists() {
            fs::create_dir_all(folder).map_err(|error| {
                format!("Cannot make the folder {}: {error}.", folder.display())
            })?;
            eprintln!("Cloning {url}.");
            git(folder, &["clone", "--quiet", "--bare", "--", url, "."])?;
        }
        git(folder, &["fetch", "--quiet", "origin", "HEAD"])?;
        let newest = git(folder, &["rev-parse", "FETCH_HEAD"])?.trim_end().to_owned();
        Ok(Self { folder: folder.to_owned(), newest, fetches: Mutex::new(()) })
    }

    /// Gets a commit that is not in the clone yet. `commit` is a hash.
    pub fn fetch(&self, commit: &str) -> Result<(), String> {
        let _one = self.fetches.lock().unwrap();
        git(&self.folder, &["fetch", "--quiet", "origin", commit]).map(drop)
    }

    /// The names and the e-mails in the history, and what the model reads in their place.
    pub fn people(&self) -> Result<Vec<(String, &'static str)>, String> {
        let history =
            git(&self.folder, &["log", "--all", &self.newest, "--format=%ae%n%ce%n%an%n%cn"])?;
        let mut people: Vec<&str> = history
            .lines()
            // A name of one word can also be a word of the code.
            .filter(|text| text.contains([' ', '@']))
            .collect();
        // A long text first: a short one can be a part of it.
        people.sort_by(|one, two| two.len().cmp(&one.len()).then(one.cmp(two)));
        people.dedup();
        let other = |text: &str| if text.contains('@') { "person@example.com" } else { "A Person" };
        Ok(people.into_iter().map(|text| (text.to_owned(), other(text))).collect())
    }
}

fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    let ran = Command::new("git")
        .args(args)
        .current_dir(folder)
        // It never asks for a password.
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|error| format!("Cannot run git: {error}."))?;
    if !ran.status.success() {
        return Err(String::from_utf8_lossy(&ran.stderr).trim_end().to_owned());
    }
    Ok(String::from_utf8_lossy(&ran.stdout).into_owned())
}
