//! The shell with no real program: CI does not have them. `cat` here only copies its input.

use std::fs;

use super::*;
use crate::tests::{Repository, repository};

const CAT: &str = r#"(module
  (import "wasi_snapshot_preview1" "fd_read" (func $read (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $write (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (func (export "_start")
    (loop $more
      (i32.store (i32.const 0) (i32.const 1024))
      (i32.store (i32.const 4) (i32.const 1024))
      (drop (call $read (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 8)))
      (i32.store (i32.const 4) (i32.load (i32.const 8)))
      (drop (call $write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))
      (br_if $more (i32.load (i32.const 4))))))"#;

/// The programs of the tests, in a folder that `temp` keeps.
pub fn programs(temp: &tempfile::TempDir) -> Programs {
    let folder = temp.path().join("programs");
    fs::create_dir_all(&folder).unwrap();
    // The shell itself does the commands of git of these tests, but only when it has git.
    for name in ["coreutils.wasm", "git.wasm"] {
        fs::write(folder.join(name), wat::parse_str(CAT).unwrap()).unwrap();
    }
    Programs::load(&folder, &temp.path().join("compiled"), 2).unwrap()
}

fn shell(temp: &tempfile::TempDir) -> (Shell, Repository) {
    let (repository, origin) = repository(temp);
    (Shell::open(Arc::new(programs(temp)), Arc::new(origin)).unwrap(), repository)
}

#[test]
fn it_works_as_bash() {
    let temp = tempfile::tempdir().unwrap();
    let (shell, _) = shell(&temp);
    for (script, says) in [
        ("echo a | cat", "a\n"),
        ("for i in 1 2; do echo \"$i\" | cat; done", "1\n2\n"),
        ("x=$(echo a | cat); echo \"<$x>\"", "<a>\n"),
        ("echo b | cat && echo c || echo d", "b\nc\n"),
        ("pwd; cd src && pwd; cd ..; test -f a.txt && echo yes", "/repo\n/repo/src\nyes\n"),
        ("echo src/*.rs; cat < a.txt", "src/b.rs\nnew\n"),
        ("echo lost > /dev/null", "(no output)"),
        ("false", "(no output)\n(exit code 1)"),
        ("cd nowhere", "bash: line 1: cd: nowhere: No such file or directory\n(exit code 1)"),
    ] {
        assert_eq!(shell.answer(script), says, "{script}");
    }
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

#[test]
fn a_worktree_has_the_files_and_the_history_of_its_commit() {
    let temp = tempfile::tempdir().unwrap();
    let (shell, Repository { first, last, .. }) = shell(&temp);
    let add = format!("git worktree prune\ngit worktree add --detach /tmp/repolice/x {first}");
    assert_eq!(shell.answer(&add), format!("HEAD is now at {} one\n", &first[..7]));
    // It stays for the next scripts, and the checkout of the newest commit stays as it was.
    assert_eq!(shell.answer("cat < /tmp/repolice/x/a.txt; cat < a.txt"), "old\nnew\n");
    let head = "cd /tmp/repolice/x && cat < .git/refs/heads/main; cat < /repo/.git/refs/heads/main";
    assert_eq!(shell.answer(head), format!("{first}\n{last}\n"));
    assert!(shell.answer(&add).contains("already exists"));

    assert!(shell.answer("rm -rf /repo/src").contains("Read-only file system"));
    assert_eq!(shell.answer("rm -rf /tmp/repolice/x /tmp/nothing"), "(no output)");
    assert_eq!(shell.answer("test -e /tmp/repolice/x || echo gone"), "gone\n");
    assert_eq!(shell.answer("test -d src && echo here"), "here\n");
}

#[test]
fn a_fetch_gets_a_new_commit() {
    let temp = tempfile::tempdir().unwrap();
    let (shell, repository) = shell(&temp);
    let new = repository.commit("a.txt", "newer\n", "three");
    let add = format!("git worktree add --detach /tmp/x {new}");
    assert!(shell.answer(&add).contains("cannot read the commit"));
    let said = shell.answer(&format!("git fetch origin {new} && {add} && cat < /tmp/x/a.txt"));
    assert!(said.ends_with("three\nnewer\n"), "{said}");
}

#[test]
fn a_long_output_loses_its_middle() {
    assert_eq!(cut(b"abcdef", 6), "abcdef");
    assert!(
        cut(b"abcdefgh", 4).starts_with("ab\n... 4 bytes") && cut(b"abcdefgh", 4).ends_with("gh")
    );
}
