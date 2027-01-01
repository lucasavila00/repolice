# repolice

repolice is a linter. Its rules are free-form text, so a model does the matching. An example of a rule: "the role of a package decides what is in it".

The rules are the goals of your repository, in files next to its code. You can put as many agents as you want on them.

It checks the packages that changed, one rule and one package at a time. Two different models look at each check, because one model makes the same mistake again. The first look of a model is about the full package, and its next ones are about what changed. When a package did not change for three hours, the next `repolice push` asks for one more full look of two models. Your AI agent, such as Claude Code or OpenCode, takes a task, does it in its own way, and gives the answer back. You get a list of checked reports.

One server has many repositories. Each person who can sign in sees all of them.

It is like an issue tracker with a filter:

1. **Initial reports:** two different cheap models find the places that can break a rule.
2. **Checked reports:** a cheap model checks each one two times, and a strong model decides when the two do not agree. Only the right ones stay.

What you do with a checked report is not a part of repolice: correct the code, write a GitHub issue, or nothing. Only a new investigation closes a report: after you corrected the code, or after you wrote in your repository why the code is right as it is, which is a judgement ([ADR 3](docs/adr/3-repolice-ends-at-a-checked-report.md)). There is one exception: `repolice push` closes the reports of a package or a rule that is not in the repository now.

repolice calls no model and starts no agent.

## Put it in your repository

The packages are the members of a workspace of cargo, of pnpm, or of the two.

1. Write `repolice.json` at the root of the repository. It names the workspaces, and the packages that no rule looks at:

   ```json
   { "workspaces": ["Cargo.toml", "package.json"], "exclude": ["examples/old"] }
   ```

2. Write each rule in its own file, `repolice/rules/<name>.md`: its goal, the questions that an agent answers about the package before it searches, what breaks the rule, and what does not. **[Write a rule](docs/writing-rules.md)** says how, and why agents give weak answers to a naive rule.

3. Connect your AI to the server with MCP. The page of the server has the commands.

## Use it

Say this to your AI, in a checkout of the repository:

| What you say | What happens |
| --- | --- |
| "Push the checks of this repository to repolice" | The AI runs `repolice push`. Each rule and package that changed needs new looks |
| "Do the suspect tasks of repolice for `<owner>/<name>` until the queue is empty, each one in its own new subagent" | The AI searches for places that break a rule. A cheap model is enough. Say it to two AIs with different models: each check needs both. An AI stops when the rest needs another model |
| "Do the review tasks of repolice for `<owner>/<name>` until the queue is empty, each one in its own new subagent" | The AI checks each report, and each review is done two times. A cheap model is enough |
| "Do the decide tasks of repolice for `<owner>/<name>` until the queue is empty, each one in its own new subagent" | The AI decides on the reports on which the two reviews do not agree. Use a strong model |
| "Show me the checked reports of repolice for `<owner>/<name>`" | The AI lists the result |

What the AI needs for each one:

| Step | What it reads | What it runs |
| --- | --- | --- |
| Push | A checkout at the newest commit of the main branch | git and `repolice push` |
| Suspect | A checkout that has the commit of the task | Searches and git |
| Review, decide | The same | Searches and git. It can also run the code, in a temporary copy |
| Show the reports | Nothing | Nothing |

No step changes the checkout. So all the subagents can use the same one, with no worktree and no virtual machine. Do not go to another commit there while they work. An AI that runs commands with nobody who looks is safer in a virtual machine or a container: this is your choice.

The AI needs the program `repolice` only for the push. It needs git and Rust:

```sh
cargo install --locked --git https://github.com/lucasavila00/repolice repolice-cli
```

## When a report is right, and you do not want to correct it

Write a judgement in the file `repolice-judgements.md` of the package, and push it to the main branch. It is free text: name the rule, quote the line, and say why the code is right as it is.

```md
## the-role-decides: `pub fn first(list: &[Item]) -> &Item {`

Only the parser calls it, and a list of the parser always has an item.
```

The next check of the package reads it, and closes the report when the reason is good. A correction needs no judgement.

## Run a server

```sh
docker compose up --build
```

Open http://localhost:8787, and sign in as `dev@example.com` with the password `dev`.

## Work on repolice

| Folder | What it has |
| --- | --- |
| [`crates/repolice-core`](crates/repolice-core/README.md) | The words that the other crates share |
| [`crates/repolice-git`](crates/repolice-git/README.md) | The checks of a checkout: git, the workspaces and the files |
| [`crates/repolice-cli`](crates/repolice-cli/README.md) | The program `repolice` |
| [`crates/repolice-server`](crates/repolice-server/README.md) | The server: the tasks of repolice, MCP, the sign-in and the data of the pages |
| [`packages/repolice-web`](packages/repolice-web/README.md) | The pages, with React |
| [`crates/job-queue-board`](crates/job-queue-board/README.md) | The data of the page of `job-queue`. It knows nothing of repolice too |
| [`crates/job-queue`](crates/job-queue/README.md) | A job queue in Postgres, which knows nothing of repolice |
| [`crates/repolice-server/prompts`](crates/repolice-server/prompts) | The prompts. They are a part of the server |

Install Rust with [rustup](https://rustup.rs), [pnpm](https://pnpm.io) (for the pages, and for a test), [Node](https://nodejs.org) 24 or later, and `cargo install cargo-rdme cargo-shear`. CI runs these checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo shear
docker compose up --detach --wait postgres
DATABASE_URL=postgres://repolice:dev@localhost:55432/repolice cargo test --workspace --locked
cargo rdme --check    # in the folder of each crate

cd packages/repolice-web
pnpm install
pnpm run check
```

The README of a crate comes from the crate doc, at the top of `src/main.rs` or `src/lib.rs`. Edit the crate doc, and then run `cargo rdme` in the folder of the crate.

After a change of a page in `crates/repolice-server/src/pages.rs`, run `./contract.sh`: it writes the types for the browser.

A test is a story with the real program in a new git repository: `crates/repolice-cli/tests/stories.rs`.
