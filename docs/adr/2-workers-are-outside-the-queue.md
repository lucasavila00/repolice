# 2. Workers are outside the queue

Date: 2027-01-01. Status: accepted. The part about jobs for code is not built yet ([#5](https://github.com/lucasavila00/repolice/issues/5)).

## Decision

**A worker is never a part of repolice.** repolice has the tasks. What does a task is another program, which takes it with `take` and answers it with `done`.

This is true for each worker: an agent such as Claude Code or OpenCode, and also a small program of ours that calls a model with no agent ([#5](https://github.com/lucasavila00/repolice/issues/5)). Such a program runs in its own container, with its own configuration. For the tasks of agents, it uses the same public interface as each other worker, and not the database.

**The queue has jobs for agents and jobs for code.** It is one queue, and only the handler is different:

- **An agent** takes its job with `take` and answers it with `done`. These are `suspect`, `review` and `decide`.
- **Code of ours** takes its job from the queue directly, with `job-queue`. It runs in the deployment of repolice, in its own container. `take` never gives such a job to an agent.

A job of each kind can add new jobs.

**To get the next job, there is one function, and it has two sources inside:**

- **A cron function.** When its sleep ended, the queue makes an event for it. The event is not saved in the table.
- **The table in Postgres**, with the jobs that somebody added.

So a worker asks the queue for work, and does not know from which source it came. We write this in `job-queue`: our table is enough, and we do not use BullMQ.

The first cron function is the **sensor**. It runs, sleeps 1 minute after its end, and runs again. So two never run at the same time, and a slow run only makes the next one later. It looks at what changed, adds the large jobs, and ends: for each repository, it fetches the main branch, finds the checks with the same code as `repolice push`, and adds the `suspect` jobs. Then agents do them.

`repolice push` stays, for a repository that has no sensor.

## Why

- The queue stays small, and works with any worker.
- A worker can stop, change or be slow, and the queue does not.
- The key of a model and its cost stay in the worker.

## What follows

- The server calls no model, and starts no worker.
- The server does not read git, and has no access to a repository. The sensor does, in its own container.
- A new kind of work is a new kind of job, with a handler. It is not a new queue, a timer of its own or a second way to sign in.
- The server does not know which kind of worker took a task. It only saves its name.
