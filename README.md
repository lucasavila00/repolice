# repolice

repolice is a linter. Its rules are free-form text, so a model does the matching. An example of a rule: "the role of a package decides what is in it".

It checks the packages that changed, one rule and one package at a time. You send the message that starts a run to an AI agent, such as Claude Code or OpenCode. You get pull requests and GitHub issues.

It must show only real work:

- **A real problem** is corrected in a pull request. When that is much work, you get an issue: a report, which can wait.
- **A wrong result** is a defect of the linter. The run stops, and you get a pull request that corrects the rule.

The program `repolice` calls no model. It keeps the state of the work, checks the answers of the agents, and prints their prompts.

## Put it in your repository

You need git, and Rust with `cargo`. The packages are the members of a workspace of cargo, of pnpm, or of the two.

1. Write `repolice.json` at the root of the repository. It names the workspaces, and the packages that no rule looks at:

   ```json
   { "workspaces": ["Cargo.toml", "package.json"], "exclude": ["examples/old"] }
   ```

2. Write each rule in its own file, `repolice/rules/<name>.md`. Say what breaks the rule, which fact shows it, and what does not break the rule. [The rules of aula](https://github.com/lucasavila00/aula/tree/main/repolice/rules) are examples.

3. Add a command that runs one fixed commit of repolice. This is a script of `package.json`. The first call builds the program, and the next calls use it:

   ```json
   "repolice": "cargo install --quiet --locked --git https://github.com/lucasavila00/repolice --rev <full commit SHA> --root target/repolice repolice-cli && target/repolice/bin/repolice"
   ```

   Git must ignore the folder `target/`.

4. Add the message `/repolice` to your AI agent. For Claude Code, write `.claude/skills/repolice/SKILL.md`:

   ```markdown
   ---
   name: repolice
   description: Does one role of repolice, the linter whose rules are free-form text (repolice/rules). Use it when a person asks for repolice, for example "/repolice suspect" or "/repolice review".
   argument-hint: "suspect|review [model, max agents, packages]"
   ---

   Run `pnpm -s repolice prompt run` at the root of the repository, and do what it prints. The arguments of the person: $ARGUMENTS
   ```

   For OpenCode, write the same text in `.opencode/commands/repolice.md`, with only the line `description` between the two `---`.

The agents write two more folders, `repolice/suspicions/` and `repolice/outcomes/`. Commit them. To hide them in the diffs of GitHub, write this in `.gitattributes`:

```text
repolice/suspicions/** linguist-generated
repolice/outcomes/** linguist-generated
```

## Start it

### 1. Start the search

Send this message in Claude Code or OpenCode:

```text
/repolice suspect
```

The agent opens a pull request with data for the next step. Merge it, and do not read it.

### 2. Start the review

Send this message:

```text
/repolice review
```

The agent opens a pull request for each package that it corrects. Review and merge them.

We recommend a strong model here, such as Opus, because this step changes the code. For step 1, a cheap model is enough, such as DeepSeek Flash.

You can do steps 1 and 2 at the same time. Use a different checkout for each one. After a pull request that corrects repolice, do step 1 first.

### Give instructions

With no instructions, at most three agents work at the same time. Write instructions after the role:

```text
/repolice suspect with DeepSeek V4.1 Flash, max 12 agents
/repolice review only crates/list
```

### Stop and continue

Stop the agent when you want. To continue, send the same message again in the same checkout.

### The Workflow tool of Claude Code

[`repolice-workflow.js`](repolice-workflow.js) does step 1 as a script of this tool. Copy it into your repository, and give its path to the tool. Its constant `REPOLICE` is the command of your repository.

## The commands

Only the agents use the commands. The [README of `repolice-cli`](crates/repolice-cli/README.md) describes them all.

| Command | What it does |
| --- | --- |
| `repolice push` | It sends the checks of the last commit to the server |
| `repolice prompt run`, `suspect` or `review` | It prints the prompt of an agent |
| `repolice todo suspect` or `review` | It lists the work that is left for a role |
| `repolice suspect` | It saves the answer of an agent that searches |
| `repolice wrong`, `corrected` or `report` | It saves how a place ended |

## The server (new)

[`repolice-server`](crates/repolice-server/README.md) keeps the checks in a queue, and each AI takes the next one through MCP. It takes the place of the files in `repolice/suspicions/` and `repolice/outcomes/`. The steps above still work, until the server has been tested.

Connect your AI to the server with MCP, and say "push the checks of this repository to repolice". The AI gets a URL from the server, and runs `repolice push <url>` in your checkout. Then say "take a repolice task, and do it".

To run a server on your computer:

```sh
docker compose up --build
```

Open http://localhost:8787, and sign in as `dev@example.com` with the password `dev`. The page has the command that connects your AI.

## Work on repolice

| Folder | What it has |
| --- | --- |
| [`crates/repolice-core`](crates/repolice-core/README.md) | The decisions: which work is left, and if an answer is good. No files and no other programs |
| [`crates/repolice-git`](crates/repolice-git/README.md) | The checks of a checkout: git, the workspaces and the files |
| [`crates/repolice-cli`](crates/repolice-cli/README.md) | The program `repolice` |
| [`crates/repolice-server`](crates/repolice-server/README.md) | The server: the tasks of repolice, MCP, the sign-in and the page |
| [`crates/job-queue`](crates/job-queue/README.md) | A job queue in Postgres, which knows nothing of repolice |
| [`crates/repolice-cli/prompts`](crates/repolice-cli/prompts) | The prompts. They are a part of the program |

Install Rust with [rustup](https://rustup.rs), [pnpm](https://pnpm.io) (a test uses it) and `cargo install cargo-rdme`. CI runs these checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
docker compose up --detach --wait postgres
DATABASE_URL=postgres://repolice:dev@localhost:55432/repolice cargo test --workspace --locked
cargo rdme --check    # in the folder of each crate
```

The README of a crate comes from the crate doc, at the top of `src/main.rs` or `src/lib.rs`. Edit the crate doc, and then run `cargo rdme` in the folder of the crate.

A test is a story with the real program in a new git repository: `crates/repolice-cli/tests/stories.rs`.
