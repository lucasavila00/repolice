//! Stories with the real program, each in a new git repository.
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};
use std::thread::{self, JoinHandle};

use tempfile::TempDir;

const RULE: &str = "# No panic\n\nA function **never** panics.\n";
const CODE: &str = "//! A list.\n\npub fn first(list: &[u8]) -> u8 {\n    list[0]\n}\npub fn last(list: &[u8]) -> u8 {\n    \
                    *list.last().unwrap()\n}\n";

/// A repository with the crates `list` and `text`, and one rule.
struct Repo(TempDir);

impl Repo {
    fn new() -> Self {
        let repo = Self(tempfile::tempdir().unwrap());
        repo.git(&["init", "--quiet"]);
        repo.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
        for (name, code) in [("list", CODE), ("text", "//! A text.\n")] {
            let manifest = format!(
                "[package]\nname = \"the-{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
            );
            repo.write(&format!("crates/{name}/Cargo.toml"), &manifest);
            repo.write(&format!("crates/{name}/src/lib.rs"), code);
        }
        repo.write("repolice/rules/no-panic.md", RULE);
        repo.write(
            "repolice.json",
            r#"{ "workspaces": ["Cargo.toml"], "exclude": ["crates/text"] }"#,
        );
        repo.commit();
        repo
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let user = [
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ];
        assert!(
            Command::new("git")
                .args(user)
                .args(args)
                .current_dir(self.path())
                .status()
                .unwrap()
                .success()
        );
    }

    fn commit(&self) {
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--message", "change"]);
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_repolice"))
            .args(args)
            .current_dir(self.path())
            .output()
            .unwrap()
    }

    /// What a command prints when it succeeds.
    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap()
    }

    /// The error of a command that must fail.
    fn refused(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(output.stdout, b"");
        String::from_utf8(output.stderr).unwrap()
    }
}

/// A server for one request: its answer, and then the request that it got.
fn server(answer: &'static str) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/push/key", listener.local_addr().unwrap());
    let request = thread::spawn(move || {
        let mut reader = BufReader::new(listener.accept().unwrap().0);
        let (mut head, mut length) = (String::new(), 0);
        while !head.ends_with("\r\n\r\n") {
            let start = head.len();
            reader.read_line(&mut head).unwrap();
            if let Some(value) = head[start..].to_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        reader.get_mut().write_all(answer.as_bytes()).unwrap();
        head + str::from_utf8(&body).unwrap()
    });
    (url, request)
}

#[test]
fn push_sends_each_pair_of_a_commit_that_a_remote_has() {
    let repo = Repo::new();
    // The hours have no default.
    for args in [
        &["push", "http://127.0.0.1:1/push/key"][..],
        &["push", "--full-after-hours", "HOURS", "http://127.0.0.1:1/push/key"],
    ] {
        assert!(repo.refused(args).contains("--full-after-hours <hours>"));
    }
    let only_here =
        repo.refused(&["push", "--full-after-hours", "24", "http://127.0.0.1:1/push/key"]);
    assert_eq!(only_here, "The last commit is only on this computer. Push it with git first.\n");
    repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);

    let (url, request) =
        server("HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\n1 new");
    assert_eq!(repo.ok(&["push", "--full-after-hours", "24", &url]), "1 new\n");
    let request = request.join().unwrap();
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("POST /push/key "), "{head}");
    let hash = |of: &str| {
        let output = Command::new("git").args(["rev-parse", of]).current_dir(repo.path()).output();
        String::from_utf8(output.unwrap().stdout).unwrap().trim_end().to_owned()
    };
    // The package `text` is excluded.
    let check = serde_json::json!({
        "rule": "no-panic",
        "package": "crates/list",
        "rule_hash": hash("HEAD:repolice/rules/no-panic.md"),
        "package_hash": hash("HEAD:crates/list"),
    });
    let sent: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(
        sent,
        serde_json::json!({ "full_after_hours": 24, "skip_test_changes": true, "product_hashes": sent["product_hashes"], "batching": { "packages": {}, "rules": {} }, "checks": { "commit": hash("HEAD"), "checks": [check] } })
    );

    let (url, _) =
        server("HTTP/1.1 403 Forbidden\r\ncontent-length: 3\r\nconnection: close\r\n\r\nold");
    assert_eq!(repo.refused(&["push", "--full-after-hours", "24", &url]), "old\n");

    repo.write("crates/list/src/lib.rs", "");
    let changed =
        repo.refused(&["push", "--full-after-hours", "24", "http://127.0.0.1:1/push/key"]);
    assert!(changed.starts_with("The rules or the packages have changes."), "{changed}");
}

#[test]
fn the_packages_are_the_members_of_the_two_workspaces() {
    let repo = Repo::new();
    repo.write("package.json", r#"{ "private": true }"#);
    repo.write("pnpm-workspace.yaml", "packages:\n  - packages/*\n");
    repo.write("packages/list/package.json", r#"{ "name": "the-list" }"#);
    repo.write(
        "repolice.json",
        r#"{ "workspaces": ["Cargo.toml", "package.json"], "exclude": ["crates/list"] }"#,
    );
    repo.commit();
    repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let (url, request) =
        server("HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok");
    repo.ok(&["push", "--full-after-hours", "24", &url]);
    let request = request.join().unwrap();
    let sent: serde_json::Value =
        serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
    let packages: Vec<_> = sent["checks"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| &check["package"])
        .collect();
    assert_eq!(packages, ["crates/text", "packages/list"]);

    let config = |text: &str| {
        repo.write("repolice.json", text);
        repo.refused(&["push", "--full-after-hours", "24", "http://127.0.0.1:1/push/key"])
    };
    assert_eq!(
        config(r#"{ "workspaces": ["Cargo.toml"], "exclude": ["the-list"] }"#),
        "repolice.json excludes `the-list`, but no workspace member has this path. Correct it or delete it.\n"
    );
    assert!(
        config(r#"{ "workspaces": ["go.mod"], "exclude": [] }"#)
            .contains("unknown variant `go.mod`")
    );
    assert!(
        config(r#"{ "workspaces": [], "exclude": [], "folders": [] }"#)
            .contains("unknown field `folders`")
    );
}

#[test]
fn small_packages_are_a_batch_that_lint_asks_for() {
    let repo = Repo::new();
    let lint = || {
        let output = repo.run(&["lint"]);
        (output.status.success(), String::from_utf8(output.stdout).unwrap())
    };
    let config = |batches: &str| {
        let text = format!(
            r#"{{ "workspaces": ["Cargo.toml"], "exclude": [], "batching": {{ "packages": {batches} }} }}"#
        );
        repo.write("repolice.json", &text);
    };
    config("{}");
    let (is_good, said) = lint();
    assert!(
        !is_good
            && said.contains("waste-of-work: crates/list has ")
            && said.contains("waste-of-work: crates/text has "),
        "{said}"
    );

    repo.write("crates/text/src/long.rs", &"// A line.\n".repeat(1500));
    config(r#"{ "small": ["crates/text", "crates/list"] }"#);
    repo.commit();
    assert_eq!(
        lint(),
        (true, "A full check has 2 looks. An AI gets them in 1 parts.\n".to_owned())
    );

    repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let (url, request) =
        server("HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok");
    repo.ok(&["push", "--full-after-hours", "24", &url]);
    let request = request.join().unwrap();
    let sent: serde_json::Value =
        serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(sent["checks"]["checks"].as_array().unwrap().len(), 2);
    assert_eq!(sent["batching"]["packages"]["small"].as_array().unwrap().len(), 2);

    repo.write("repolice/rules/no-copy.md", RULE);
    let both = r#"{ "workspaces": ["Cargo.toml"], "exclude": ["crates/list"], "batching": { "rules": { "good": ["no-panic", "no-copy"] } } }"#;
    repo.write("repolice.json", both);
    repo.commit();
    assert_eq!(
        lint(),
        (true, "A full check has 2 looks. An AI gets them in 1 parts.\n".to_owned())
    );

    for (batches, why) in [
        (r#"{ "small": ["crates/list"] }"#, "needs two parts or more"),
        (r#"{ "small": ["crates/list", "crates/gone"] }"#, "has `crates/gone`, which is not there"),
        (
            r#"{ "a": ["crates/list", "crates/text"], "b": ["crates/list", "crates/text"] }"#,
            "The batch `b`",
        ),
    ] {
        config(batches);
        let said = repo.refused(&["lint"]);
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn a_test_changes_only_one_of_the_two_hashes() {
    let repo = Repo::new();
    let pushed = |option: &[&str]| {
        repo.commit();
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let (url, request) =
            server("HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok");
        repo.ok(&[&["push", "--full-after-hours", "24"], option, &[&*url]].concat());
        let request = request.join().unwrap();
        let sent: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
        let all = text(&sent["checks"]["checks"][0]["package_hash"]);
        (all, text(&sent["product_hashes"]["crates/list"]), sent["skip_test_changes"] == true)
    };
    repo.write("a", "1");
    let (all, product, skips) = pushed(&[]);
    assert!(skips);
    // The first tests of the package, in a file of its own and inline.
    repo.write("crates/list/tests/a.rs", "#[test]\nfn a() {}\n");
    repo.write(
        "crates/list/src/lib.rs",
        &format!("{CODE}\n#[cfg(test)]\nmod tests {{\n    // }}\n}}\n"),
    );
    let (new_all, same, skips) = pushed(&["--skip-test-changes=false"]);
    assert!(!skips && new_all != all);
    assert_eq!(same, product);
    repo.write("crates/list/src/lib.rs", "//! Nothing.\n");
    assert_ne!(pushed(&["--skip-test-changes=true"]).1, product);
    let wrong = ["push", "--full-after-hours", "24", "--skip-tests", "http://127.0.0.1:1/push/key"];
    assert!(repo.refused(&wrong).contains("--skip-test-changes=<true|false>"));
}
