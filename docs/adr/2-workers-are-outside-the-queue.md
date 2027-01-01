# 2. Workers are outside the queue

Date: 2027-01-01. Status: accepted. The cron and the sensor are not built yet ([#5](https://github.com/lucasavila00/repolice/issues/5)).

## Decision

**A worker is never a part of repolice.** repolice has the tasks. What does a task is another program, which takes it with `take` and answers it with `done`.

There are two ways to be a worker:

- **An agent**, such as Claude Code or OpenCode, on the computer of a person. It uses `take` and `done` through MCP.
- **The worker of the deployment**: one program of ours, in one container next to the server ([#5](https://github.com/lucasavila00/repolice/issues/5)). It is generic: it does each job that it can. The first one is the sensor, below. Later it does tasks also, with a model and no agent ([ADR 4](4-the-shell-of-the-worker.md)). It uses the queue directly, so it needs no sign-in.

**All jobs are the same.** A job has a name and data, it is in our table in Postgres, and it is tried again when it fails. A worker asks for the names that it can do. A job can add other jobs.

**Only `dequeue` knows about cron.** A queue can have a cron: a name, and how long to sleep between two runs. When a worker calls `dequeue` and the sleep is over, `dequeue` makes the job at that moment. From then on, it is a job as each other one. We write this in `job-queue`, and do not use BullMQ.

The first cron is the **sensor**. Its job fetches the main branch of a repository, finds the checks with the same code as `repolice push`, adds the `suspect` jobs of what changed, and ends. Then it sleeps 1 minute, counted from its end, so two never run at the same time. The worker of the deployment does it, and has git for it.

`repolice push` stays, for a repository that has no sensor.

## Why

- The queue stays small, and works with any worker.
- A worker can stop, change or be slow, and the queue does not.
- The key of a model and its cost stay in the worker.

## What follows

- The server calls no model, and starts no worker.
- The server does not read git, and has no access to a repository. A worker does.
- New work is a job with a new name, and a handler in the worker of the deployment. It is not a new container, a new queue, a timer of its own or a second way to sign in.
- The server does not know which kind of worker took a task. It only saves its name.
