# 2. Jobs, dequeue, and workers outside the server

Date: 2027-01-01. Status: accepted. The cron, the worker of the deployment and the sensor are not built yet ([#5](https://github.com/lucasavila00/repolice/issues/5)).

## Decision

**The queue has the design of BullMQ, in our own code and on our table in Postgres.** It has two primitives:

- **A job**: a name, a key and data. The queue does not know what a name means, who does the job, or what made it. All jobs are the same: each one is saved, has a lock, and is tried again when it fails. A job can add other jobs.
- **`dequeue`**: a worker asks for the names that it can do, and gets the next job.

**Only `dequeue` knows about cron.** A cron is a name and a time to sleep. When a worker calls `dequeue`, no job with this name is open, and the last one ended longer ago than this time, `dequeue` adds the job. From then on, it is a job as each other one.

**The server does no job.** It has the pages and MCP. A worker does the jobs. A worker is a loop: `dequeue`, call the handler of the name, then say that the job is done or that it failed. There are two:

- **One generic worker in the deployment**, in one container next to the server. It does each job that it has a handler for. It uses the queue directly, so it needs no sign-in.
- **An agent**, such as Claude Code or OpenCode, on the computer of a person. It does the same with `take` and `done`, through MCP.

**The first cron is the `sensor`**, one for each repository, with a sleep of 1 minute after its end. Its handler fetches the main branch, finds the checks with the same code as `repolice push`, and adds the `suspect` jobs of what changed. Later, the same worker gets handlers for `suspect`, `review` and `decide`, with a model and the shell of [ADR 4](4-the-shell-of-the-worker.md).

`repolice push` stays, for a repository that has no sensor.

## Why

- The queue stays small, and works with any worker.
- A worker can stop, change or be slow, and the queue does not.
- The key of a model and its cost stay in the worker.

## What follows

- The server calls no model, reads no git and starts no worker.
- New work is a new name and a handler in the worker. It is not a new kind of job, a new container, a timer or a second way to sign in.
- The queue does not know which worker took a job. It only saves its name.
