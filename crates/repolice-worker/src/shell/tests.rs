//! The shell with the real programs, next to the bash of this computer.

use std::process::Command;
use std::sync::LazyLock;

use tempfile::TempDir;

use super::*;
use crate::tests::{Repository, repository};

/// The programs, compiled one time for all the tests.
pub static PROGRAMS: LazyLock<Arc<Programs>> = LazyLock::new(|| {
    let cache = std::env::temp_dir().join("repolice-worker-tests");
    Arc::new(Programs::load(&cache, 4).unwrap())
});

fn shell(temp: &TempDir) -> (Shell, Repository) {
    let (repository, origin) = repository(temp);
    (Shell::open(PROGRAMS.clone(), Arc::new(origin)).unwrap(), repository)
}

#[test]
fn it_gives_what_bash_gives() {
    let temp = tempfile::tempdir().unwrap();
    let (shell, repository) = shell(&temp);
    for script in [
        "cat a.txt | head -n 1; echo \"<$(wc -l < a.txt)>\"",
        "for i in 1 2; do echo \"$i\" | sed 's/^/n/'; done",
        "x=$(echo a b | tr ' ' '\\n' | sort -r | tr '\\n' ,); echo \"$x\"",
        "grep -n nothing a.txt && echo c || echo d",
        "cd src && pwd | sed 's/.*[/]//'; ls; cd .. && test -f a.txt && echo yes",
        "echo src/*.rs; sed -n '1,2p' src/b.rs",
        "find . -name '*.rs' -not -path './.git/*' | sort",
        "echo lost > /dev/null",
        "false",
        "ls nowhere 2> /dev/null; echo $?",
        "grep x nowhere",
        "cd nowhere",
        "if grep -q 'fn b' src/b.rs; then printf '%s\\n' one; else echo two; fi",
        "echo '{\"a\":[1,2]}' | grep -o '[0-9]' | paste -sd+",
        "git log --oneline; git status --short; git show HEAD:a.txt",
        "git diff HEAD~1 HEAD -- a.txt | tail -n 3",
        "git grep -n 'fn b' && git blame -s src/b.rs",
        "git log --format=%an,%ae -1",
    ] {
        let real = Command::new("bash")
            .args(["-c", script])
            .current_dir(&repository.folder)
            .env("LC_ALL", "C.UTF-8")
            .output()
            .unwrap();
        let Ran::Ended { code, out, err } = shell.run(script) else { panic!("{script}") };
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        assert_eq!(
            (code, text(&out), text(&err)),
            (real.status.code().unwrap(), text(&real.stdout), text(&real.stderr)),
            "{script}"
        );
    }
    // These are not on each computer.
    assert_eq!(shell.answer("rg -n 'fn \\w' -g '*.rs'"), "src/b.rs:1:fn b() {}\n");
    assert_eq!(shell.answer("echo '{\"a\":[1,2]}' | jq -c .a"), "[1,2]\n");
    assert_eq!(shell.answer("awk '{ print $2 }' src/b.rs"), "b()\n");
    assert_eq!(shell.answer("true"), "(no output)");
    assert_eq!(shell.answer("echo a; false"), "a\n(exit code 1)");
}

#[test]
fn it_refuses_what_it_does_not_do_as_bash() {
    let temp = tempfile::tempdir().unwrap();
    let (shell, _) = shell(&temp);
    for script in [
        "echo x > a.txt",
        "echo first; cargo test",
        "sleep 1 &",
        "eval 'echo a'",
        "sed -i s/a/b/ a.txt",
        "git commit -m x",
        "git worktree add -b other /tmp/x HEAD",
        "git fetch https://example.com abcdef1",
        "rm a.txt",
        "find . -delete",
    ] {
        let said = shell.answer(script);
        // Also nothing of what comes before it ran.
        assert!(said.starts_with("The shell refused this, and nothing ran: "), "{script}: {said}");
    }
}

/// The lines are those of `files.md` of the server.
#[test]
fn a_worktree_has_the_files_and_the_history_of_its_commit() {
    let temp = tempfile::tempdir().unwrap();
    let (shell, Repository { first, .. }) = shell(&temp);
    let add = format!(
        "find /tmp/repolice -mindepth 1 -maxdepth 1 -mmin +180 -exec rm -rf '{{}}' +
         git worktree prune
         git cat-file -e {first} || git fetch origin {first}
         git worktree add --detach /tmp/repolice/x {first}"
    );
    let said = shell.answer(&add);
    assert!(said.starts_with(&format!("HEAD is now at {} one\n", &first[..7])), "{said}");
    // It stays for the next scripts, and the checkout of the newest commit stays as it was.
    assert_eq!(shell.answer("cat /tmp/repolice/x/a.txt a.txt"), "old\nnew\n");
    let log = "cd /tmp/repolice/x && git log --all --format=%s && git status --short";
    assert_eq!(shell.answer(log), "one\n");
    assert_eq!(shell.answer("git log --format=%s"), "two\none\n");
    assert!(shell.answer(&add).contains("already exists"));

    assert!(shell.answer("rm -rf /repo/src").contains("Read-only file system"));
    assert_eq!(shell.answer("rm -rf /tmp/repolice/x /tmp/nothing"), "(no output)");
    assert_eq!(shell.answer("test -e /tmp/repolice/x || ls"), "a.txt\nsrc\n");
}

#[test]
fn a_fetch_gets_a_new_commit() {
    let temp = tempfile::tempdir().unwrap();
    let (shell, repository) = shell(&temp);
    let new = repository.commit("a.txt", "newer\n", "three");
    let add = format!("git worktree add --detach /tmp/x {new}");
    assert!(shell.answer(&add).contains("cannot read the commit"));
    let said = shell.answer(&format!(
        "git cat-file -e {new} || git fetch origin {new} && {add} && cat /tmp/x/a.txt"
    ));
    assert!(said.contains("three\nnewer\n"), "{said}");
}

#[test]
fn a_long_output_loses_its_middle() {
    assert_eq!(cut(b"abcdef", 6), "abcdef");
    let said = cut(b"abcdefgh", 4);
    assert!(said.starts_with("ab\n... 4 bytes") && said.ends_with("gh"), "{said}");
}
