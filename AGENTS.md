# Repository instructions

This file is for who works on repolice. [README.md](README.md) says what repolice is, and the README of each crate says what it refuses. A decision is in an ADR (`docs/adr/`).

## repolice is a library, not a coordinator

repolice is a queue. An AI takes a task, does it in its own way, and gives the answer back. repolice starts no agent, session, machine or worktree, and knows nothing of credits or cost.

This is true also when you test it. Send one message to one AI, and let it work. Do not write a script that starts a session for each task.

## How to prompt another AI

The AI that gets your message knows nothing of this conversation, and does not choose a good way to work by itself. Say these things:

1. **The goal and its end**: which tasks, of which repository, and when to stop.
2. **One new subagent for each task.** The first AI only starts subagents: it takes no task and reads no code. If it does the tasks itself, they all fill one context.
3. **The largest number at the same time.** It is three when the owner says no number.
4. **What a subagent answers:** the line that `done` or `take` gives for it. It says what is left, and only this says that the queue is empty. The result is in the queue.
5. **The model.** `take` needs the exact name of the model that does the task. A subagent writes its own model, and not that of the first AI. The configuration of the server has a list of the models that can do each kind: `hint`, `suspect`, `review` and `decide`. A model that is in no list gets no task. Two different models do the two reviews of a report, so the review tasks need an AI of each one. An AI that `take` refuses tries no other name: a person registers the model.

> Do the suspect tasks of repolice for `<owner>/<name>` until a subagent answers NO suspect TASK. Do each task in its own new subagent, at most 3 at the same time. The subagent itself calls `take` (one task, with the exact name of the model that the subagent runs on), does it, calls `done`, and answers you with the line that `done` or `take` gives. When `take` refuses, stop and tell me what it says. You take no task and read no code.

After some minutes, look at the session: are there subagents, and does the context of the first AI stay small? If not, correct it with one message.

## The goal of repolice

A repository writes its goals in files next to its code, and many agents work on them. An agent gives a weak answer when it can: it says "good" and did not read. So each answer comes with a proof of work, and a prompt or a rule that only says "make it perfect" is a defect. [Write a rule](docs/writing-rules.md) has the reasons: read it before you change a prompt, a rule or the form of an answer.

## Wall of shame

Ideas that agents had and the owner rejected. Do not design, build or propose them.

| The bad idea | What we do |
| --- | --- |
| The table of the queue has columns for rules, packages, models or kinds of tasks. | `job-queue` is like BullMQ: a name, a key and JSON. What a task means is in `repolice-server`, which is built on it. The checks are a table of `repolice-server`, and `take` makes a `suspect` job from it ([ADR 2](docs/adr/2-workers-are-outside-the-queue.md)). |
| The server of repolice reads git, now or later. | `repolice push` finds the checks on a computer. Later, a job of the queue does it, in the worker next to the server (#5, [ADR 2](docs/adr/2-workers-are-outside-the-queue.md)). |
| A second way to do a thing that we have, such as a sign-in only for the command. | Use what is there: an AI that has MCP gets a URL for the command. |
| A script or an agent from outside leads the AI that does the tasks. | The AI coordinates its own work. |
| One AI does all the tasks in its own context. | Each task has its own new subagent. |
| A number that counts reports next to one that counts checks, or a task that is a part of a check. | The check, which is one rule and one package, is the unit of the work and of its numbers ([ADR 5](docs/adr/5-the-check-is-the-unit-of-work.md)). |
| Buttons on the page to retry, delete or change a job. | Agents do all the actions, and a person watches. The most is one pause for each queue ([ADR 1](docs/adr/1-agents-act-and-a-person-watches.md)). |
| The server of repolice does tasks itself, for example with model calls. | A worker does them: an agent with `take` and `done`, or the worker next to the server ([ADR 2](docs/adr/2-workers-are-outside-the-queue.md)). |
| Different kinds of jobs or workers in the queue, a timer, a container for one kind of work, or a sign-in for our own worker. | There are jobs and one `take`. New work is a new name and a handler ([ADR 2](docs/adr/2-workers-are-outside-the-queue.md)). |
| Our worker uses an agent framework, or our own copies of `rg`, `grep` and `sed`. Or speed is the measure of its shell. | The real programs run on WASI, one core for each task, and the right output is the measure ([ADR 4](docs/adr/4-the-shell-of-the-worker.md)). |
| repolice corrects code, opens pull requests, writes GitHub issues, or has a way to close a report directly. | It ends at a list of checked reports, and only a new investigation closes one, or a push in which its package or its rule is gone. To close one and not correct it, write a judgement in the package ([ADR 3](docs/adr/3-repolice-ends-at-a-checked-report.md)). |
| Call a right report trivial or noise because no user meets a bug, or measure a rule by its number of reports. | The goal in the rule says what real work is. A good rule gives few reports after the code is corrected: it then keeps the code good. |
| Keep a goal of the owner only in the memory of an agent, or put it in a prompt of repolice. | The goal is in the rule, in the repository that it is for. The prompts say only how a task works. |
| A release of repolice restarts aula-cloud, which is on the same VM. | Only the containers of repolice restart. |

## The pages

They use React, Inertia, Tailwind and Kumo, in the same way as aula. The tools are git dependencies of aula: see [its README](packages/repolice-web/README.md). Do not make a frontend tool here. When aula needs a change, open a pull request there, and then use its commit.

## How to work

- **Build the smallest thing that works**, and test it with real tasks. Put an idea for later in an issue with the label `later`, and do not build it.
- Before you build, look for the issue. When there is none, write it and ask.
- Ask when a decision is for the owner. Do not ask again for what an issue or this file says.
- Until the first real use, change a table in its first migration, and empty the queue (`repolice/reset.sh` in the repository aulahub). Then add migrations.
- Never push to `main`. Open a pull request: the owner merges it.
- To release, push a tag `v<version>` of a commit of `main`. Then change the version in the repository aulahub, with a pull request too. Its README has the deploy.

## Checks

The README has the commands that CI runs, in "Work on repolice". Let CI run those that compile Rust: they load the computer of the owner. `pnpm install` in `packages/repolice-web` installs a git hook that runs the fast ones before each push. After a change of a query or a table, run `./queries.sh`.

## Worktrees

A new worktree needs a long `pnpm install` and a cold Rust build. Reuse one instead, as in aula.

1. The coordinator gives each agent a worktree in its brief. A worktree is free when its agent is done.
2. The agent starts its branch in that worktree, then installs:

   ```sh
   git fetch origin main && git switch -c <branch> origin/main
   (cd packages/repolice-web && pnpm install)
   ```

   `pnpm install` is fast in a used worktree, and Cargo reuses `target/`.
3. The agent works only in its worktree, and pushes all of its work.
4. Make a new worktree only when every worktree has an agent. Name it by a slot number, not by its task: `../repolice-pool/1`, `../repolice-pool/2`. The branch changes; the slot stays.

Cargo keeps the files of old builds in `target/`. To get the disk space back, run `cargo clean` in a worktree that no agent uses. Make no worktree in another place, such as a temporary folder: nobody cleans it.

## Text

Write docs, comments and issues in Simplified Technical English: short sentences, simple words, and no word that only we know.
