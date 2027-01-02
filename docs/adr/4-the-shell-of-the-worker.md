# 4. The worker runs real programs on WASI, and no real shell

Date: 2027-01-01. Status: accepted. It is the shell of `repolice work` ([`repolice-worker`](../../crates/repolice-worker/README.md)), which has no command that writes a file yet.

## Decision

This is about the small worker of ours that calls a model with no agent ([ADR 2](2-workers-are-outside-the-queue.md), [#5](https://github.com/lucasavila00/repolice/issues/5)).

**The model gets a shell, because it knows bash.** It writes `rg -n foo src | head -20`, as in an agent. Behind it there are three parts:

- **The runner is ours.** It parses the bash, and runs pipes, lists, loops and variables. It is for the scripts that an agent writes now, and not for old scripts. **It never behaves in a different way from bash.** What it does not support, or what is not clear, it refuses before anything runs, and it says what to write in its place.
- **Each command is the real program, compiled to WASI**: the real ripgrep, and not a copy of it. WASI is the small set of system calls of WebAssembly. wasmtime runs the program inside the worker.
- **The worker answers the system calls.** The files are in memory, for each task: a read comes from the git commit, with no checkout, and a write stays on top of it (copy on write) until the task ends. `git worktree add` makes a folder in memory too. There is no network: only `git fetch origin <commit>` gets something, and our program does it.

**This is the sandbox.** A program can do only what we answer. We add no second protection in case it fails: if we do not trust it, we take another one.

**The measure is the right output, and not speed.** Each task uses one core, and many tasks run at the same time. So 8 seconds on one core is as good as 1 second on eight. WASI can be some times slower than a native program.

## Why

- The model knows the options and the output of the real programs. Each difference costs it a step, or gives a wrong answer.
- We looked at 12,337 shell calls of DeepSeek in OpenCode. 94% need only commands, quotes, pipes, `&&`, `||`, `;` and redirects, so the runner can be small.
- A refusal is cheap: the model reads it and writes another command. A wrong output with no error is not, because nobody sees it.

## What we did not take

- **An agent such as OpenCode, or a framework for agents.** A task needs one loop and one shell.
- **bashkit**, a library that writes bash and each program again in Rust. It has about 290,000 lines, and its `rg` is not ripgrep.
- **Special tools in place of a shell**, such as `search` and `read`. The model knows bash better.

## What follows

- The list of the programs, with how often a model used each one, is in [#5](https://github.com/lucasavila00/repolice/issues/5). Some come later, such as `python3`.
- `curl`, and builds such as `cargo` and `pnpm`, do not work. A task that needs them is for an agent.
- If a measurement shows that a common command is too slow, we can write that one in Rust, for the exact forms that we know. All other forms go to the real program, and the two must give the same output on real commands. We do not build this before we need it.
