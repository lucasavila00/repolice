# 2. Jobs, one take, and workers outside the server

Date: 2027-01-02. Status: accepted.

## Decision

**The queue is our own code, on our table in Postgres.** It has two primitives:

- **A job**: a name, a key and data. The queue does not know what a name means, who does the job, or what made it. All jobs are the same: each one is saved, has a lock, and has a number of attempts. A job can add other jobs.
- **`take`**: a worker asks for the names that it can do, and gets the next job, with its lock.

**Work comes from sources, and there is one `take` for all of them.** The sources are different only in how they know that there is work. After that, all is the same: the lock, the attempts, the result, the history and the page.

| Source | There is work when | Names |
| --- | --- | --- |
| The queue | A job waits. The end of another job added it | `review`, `decide` |
| The checks | A check waits for its `suspect` look, or the model of this worker gave no hint for it | `suspect`, `hint` |

`take` asks the queue first, so the reviews are done before new places are searched. When no job waits, it asks the source: a function that the app gives to it, which says which job to make for this worker. `take` adds the job and locks it in one step. A queue that is paused asks no source. There is no system of plugins.

**The checks are a table of `repolice-server`, and not jobs that wait.** To find places is not a list of work. It is a condition that we keep true: a model that is good at it looked at this rule and this package, as the code is now. Each commit makes it false again. A `suspect` job is this look. It has one attempt: when it ends with no answer, the check still needs the look. The reviews are a list of work: each one is done one time. The second review of a report is for another model than the first one, because the same model makes the same mistake again. Its job has the name of the first model, and `take` leaves it for another worker.

**Each model is registered on the server.** The configuration has a list of models for `hint`, `suspect`, `review` and `decide`. Each list permits only its own kind, and a model that is in no list gets no task. A `hint` job is the same search as `suspect`, and never moves a check to its next step. Its places have a review with those of the `suspect` look, or after it.

**The server does no job.** It has the pages and MCP. A worker is outside: it calls `take`, does the job, and calls `done` or `fail`, all through MCP. There are two:

- **An agent of a person**, such as Claude Code or OpenCode.
- **`repolice work`**, our own harness: a model of a provider, with the shell of [ADR 4](4-the-shell-of-the-worker.md). It asks the tool `waiting` how many jobs there are, and starts an agent for each. Its model calls `take` and `done` itself.

**A person sends the checks with `repolice push`.** To do a push for each new commit is a command of its own, `repolice sensor` ([#85](https://github.com/lucasavila00/repolice/issues/85)). It is no job of the queue.

## Why

- The queue stays small, and works with any worker.
- Models are not equally good. In a test, one model found 7 of 13 known problems, and two others found 2 each. So the "nothing found" of some models proves nothing, and the places that they find are still useful.
- repolice must know which model did which look, at the moment when a worker asks. A job that waits cannot know it.
- A worker can stop, change or be slow, and the queue does not.
- The key of a model and its cost stay in the worker.

## What follows

- The server calls no model, reads no git and starts no worker.
- New work is a new name, and its text in the answer of `take`. It is not a new kind of job or a second way to sign in.
- The queue does not know which worker took a job, and knows no model. It only saves the name of the worker. `repolice-server` writes the model in the data of the job.
