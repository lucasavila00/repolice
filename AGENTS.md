# Repository instructions

This file is for who works on repolice. [README.md](README.md) says what repolice is, and the README of each crate says what it refuses.

## repolice is a library, not a coordinator

repolice is a queue. An AI takes a task, does it in its own way, and gives the answer back. repolice starts no agent, session, machine or worktree, and knows nothing of credits or cost.

This is true also when you test it. Send one message to one AI, such as "do the suspect tasks of repolice for `<owner>/<name>` until the queue is empty", and let it work. Do not write a script that starts a session for each task.

## Wall of shame

Ideas that agents had and the owner rejected. Do not design, build or propose them.

| The bad idea | What we do |
| --- | --- |
| The table of the queue has columns for rules, packages or kinds of tasks. | `job-queue` is like BullMQ: a name, a key and JSON. What a task means is in `repolice-server`, which is built on it. |
| The server reads git in its first version. | `repolice push` finds the checks on a computer. The server does it later, with the same code (#11). |
| A second way to do a thing that we have, such as a sign-in only for the command. | Use what is there: an AI that has MCP gets a URL for the command. |
| A script or an agent from outside leads the AI that does the tasks. | The AI coordinates its own work. |
| A release of repolice restarts aula-cloud, which is on the same VM. | Only the containers of repolice restart. |

## How to work

- **Build the smallest thing that works**, and test it with real tasks. Put an idea for later in an issue with the label `later`, and do not build it.
- Before you build, look for the issue. When there is none, write it and ask.
- Ask when a decision is for the owner. Do not ask again for what an issue or this file says.
- Until the first real use, change a table in its first migration, and empty the queue (`repolice/reset.sh` in the repository aulahub). Then add migrations.
- Never push to `main`. Open a pull request: the owner merges it.
- To release, push a tag `v<version>` of a commit of `main`. Then change the version in the repository aulahub, with a pull request too. Its README has the deploy.

## Checks

The README has the commands that CI runs, in "Work on repolice". Run them all before you push. After a change of a query or a table, run `./queries.sh`.

## Text

Write docs, comments and issues in Simplified Technical English: short sentences, simple words, and no word that only we know.
