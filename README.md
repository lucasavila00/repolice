# repolice

repolice is a linter. Its rules are free-form text, so a model does the matching. An example of a rule: "the role of a package decides what is in it".

The rules are the goals of your repository, in files next to its code. You can put as many agents as you want on them.

It checks the packages that changed, one rule and one package at a time. You write which models can do which step. One of them looks at each check, and other ones can give hints. The first look of a model is about the full package, and its next ones are about what changed. When a package did not change for some hours, the next `repolice push` asks for one more full look: you say how many hours, with `--full-after-hours`. A change of only tests asks for no look, but with `--skip-test-changes=false` it does. Your AI agent, such as Claude Code or OpenCode, takes a task, does it in its own way, and gives the answer back. You get a list of checked reports.

One server has many repositories. Each person who can sign in sees all of them.

It is like an issue tracker with a filter:

1. **Initial reports:** a cheap model finds the places that can break a rule. Other models can add hints, which are more places to check.
2. **Checked reports:** two different cheap models check each one, and a strong model decides when the two do not agree. Only the right ones stay. Each one has a level, and those where a person gets a wrong result today are first.

What you do with a checked report is not a part of repolice: correct the code, write a GitHub issue, or nothing. Only a new investigation closes a report: after you corrected the code, or after you wrote in your repository why the code is right as it is, which is a judgement ([ADR 3](docs/adr/3-repolice-ends-at-a-checked-report.md)). There is one exception: `repolice push` closes the reports of a package or a rule that is not in the repository now.

repolice calls no model and starts no agent.

## Put it in your repository

The packages are the members of a workspace of cargo, of pnpm, or of the two.

1. Write `repolice.json` at the root of the repository. It names the workspaces, and the packages that no rule looks at:

   ```json
   {
     "workspaces": ["Cargo.toml", "package.json"],
     "exclude": ["examples/old"],
     "batching": {
       "packages": { "small": ["crates/shop-tax", "crates/shop-units"] },
       "rules": { "who-decides": ["the-role-decides", "the-author-decides"] }
     }
   }
   ```

   Each rule has one task for each package, so a small package costs too much. `batching` names small packages, or rules with questions that are near to each other, that one AI does together: the looks, the reviews and the decisions. Each rule and package is still a task of its own, with its own answer and its own reports, so a change of one package asks for nothing in the others. `repolice lint` says which packages are too small.

2. Write each rule in its own file, `repolice/rules/<name>.md`: its goal, the questions that an agent answers about the package before it searches, what breaks the rule, and what does not. **[Write a rule](docs/writing-rules.md)** says how, and why agents give weak answers to a naive rule.

3. Connect your AI to the server with MCP. The page of the server has the commands.

## Use it

Say this to your AI, in a checkout of the repository:

| What you say | What happens |
| --- | --- |
| "Push the checks of this repository to repolice" | The AI runs `repolice push`. Each rule and package that changed needs a new look |
| "Do the suspect tasks of repolice for `<owner>/<name>` until a subagent answers NO suspect TASK, each one in its own new subagent" | The AI searches for places that break a rule. A cheap model is enough, and it must be in the list of the server |
| "Do the hint tasks of repolice for `<owner>/<name>` until a subagent answers NO hint TASK, each one in its own new subagent" | The same search, by other models. It finds more places, and the reviews check them |
| "Do the review tasks of repolice for `<owner>/<name>` until a subagent answers NO review TASK, each one in its own new subagent" | The AI checks each report. Two different models do it, so say it to an AI of each one. Cheap models are enough |
| "Do the decide tasks of repolice for `<owner>/<name>` until a subagent answers NO decide TASK, each one in its own new subagent" | The AI decides on the reports on which the two reviews do not agree. Use a strong model |
| "Show me the checked reports of repolice for `<owner>/<name>`" | The AI shows the number for each package, and reads the reports of one package at a time |

What the AI needs for each one:

| Step | What it reads | What it runs |
| --- | --- | --- |
| Push | A checkout at the newest commit of the main branch | git and `repolice push` |
| Suspect, hint | The files of the commit of the task, in a folder of its own | Searches and git |
| Review, decide | The same | Searches and git. It can also run the code in this folder |
| Show the reports | Nothing | Nothing |

All the subagents can start in the same checkout, at any commit. The prompt of each task says how to make a worktree in `/tmp/repolice` with the commit of the task, and how to remove it at the end. So you can push at any time, and you do nothing in the checkout after it. A task that stops badly leaves its folder, and a later task removes it after three hours: an AI has a task for two hours at most. An AI that runs commands with nobody who looks is safer in a virtual machine or a container: this is your choice.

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

The server needs four lists of models: `HINT_MODELS`, `SUSPECT_MODELS`, `REVIEW_MODELS` and `DECIDE_MODELS`. Each one has exact names in lower case, with no provider and with commas between them, such as `iceman-contributor-free, beam-contributor`. Only these models can do this kind of task, and the server refuses a model that is in no list. `REVIEW_MODELS` needs two or more, such as `deepseek-v4.1-flash-1214, glm-5.3-flash`. `compose.yaml` has an example.

## Work on repolice

| Folder | What it has |
| --- | --- |
| [`crates/repolice-core`](crates/repolice-core/README.md) | The words that the other crates share |
| [`crates/repolice-git`](crates/repolice-git/README.md) | The checks of a checkout: git, the workspaces and the files |
| [`crates/repolice-cli`](crates/repolice-cli/README.md) | The program `repolice` |
| [`packages/repolice-cli`](packages/repolice-cli/README.md) | The command `pnpm repolice`, which builds this program and runs it |
| [`crates/repolice-server`](crates/repolice-server/README.md) | The server: the tasks of repolice, MCP, the sign-in and the data of the pages |
| [`crates/repolice-worker`](crates/repolice-worker/README.md) | The harness of `repolice work`: a model with a shell of its own does tasks. It is one more AI for the server |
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

pnpm install
pnpm run check
```

The README of a crate comes from the crate doc, at the top of `src/main.rs` or `src/lib.rs`. Edit the crate doc, and then run `cargo rdme` in the folder of the crate.

After a change of a page in `crates/repolice-server/src/pages.rs`, run `./contract.sh`: it writes the types for the browser.

A test is a story with the real program in a new git repository: `crates/repolice-cli/tests/stories.rs`.
