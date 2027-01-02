# 2. Jobs, one take, and workers outside the server

Date: 2027-01-01. Status: accepted. The cron, the worker of the deployment and the sensor are not built yet ([#5](https://github.com/lucasavila00/repolice/issues/5), [#48](https://github.com/lucasavila00/repolice/issues/48)).

## Decision

**The queue is our own code, on our table in Postgres.** It has two primitives:

- **A job**: a name, a key and data. The queue does not know what a name means, who does the job, or what made it. All jobs are the same: each one is saved, has a lock, and has a number of attempts. A job can add other jobs.
- **`take`**: a worker asks for the names that it can do, and gets the next job, with its lock.

**Work comes from sources, and there is one `take` for all of them.** The sources are different only in how they know that there is work. After that, all is the same: the lock, the attempts, the result, the history and the page.

| Source | There is work when | Names |
| --- | --- | --- |
| The queue | A job waits. The end of another job added it | `review`, `decide` |
| The checks | A check waits for its `suspect` look, or the model of this worker gave no hint for it | `suspect`, `hint` |
| A cron, later | No job with this name is open, and the last one ended longer ago than its time to sleep | `sensor` |

`take` asks the queue first, so the reviews are done before new places are searched. When no job waits, it asks the source: a function that the app gives to it, which says which job to make for this worker. `take` adds the job and locks it in one step. A queue that is paused asks no source. There is no system of plugins.

**The checks are a table of `repolice-server`, and not jobs that wait.** To find places is not a list of work. It is a condition that we keep true: a model that is good at it looked at this rule and this package, as the code is now. Each commit makes it false again. A `suspect` job is this look. It has one attempt: when it ends with no answer, the check still needs the look. The reviews are a list of work: each one is done one time. The second review of a report is for another model than the first one, because the same model makes the same mistake again. Its job has the name of the first model, and `take` leaves it for another worker.

**Each model is registered on the server.** The configuration has a list of models for `hint`, `suspect`, `review` and `decide`. Each list permits only its own kind, and a model that is in no list gets no task. A `hint` job is the same search as `suspect`, and never moves a check to its next step. Its places have a review with those of the `suspect` look, or after it.

**The server does no job.** It has the pages and MCP. A worker does the jobs. A worker is a loop: `take`, call the handler of the name, then say that the job is done or that it failed. There are two:

- **One generic worker in the deployment**, in one container next to the server. It does each job that it has a handler for. It uses the queue directly, so it needs no sign-in.
- **An agent**, such as Claude Code or OpenCode, on the computer of a person. It does the same with `take` and `done`, through MCP.

**The first cron is the `sensor`**, one for each repository, with a sleep of 1 minute after its end. Its handler fetches the main branch, finds the checks with the same code as `repolice push`, and saves them in the table `checks`, as a push does. Later, the same worker gets handlers for `suspect`, `review` and `decide`, with a model and the shell of [ADR 4](4-the-shell-of-the-worker.md).

`repolice push` stays, for a repository that has no sensor.

## Why

- The queue stays small, and works with any worker.
- Models are not equally good. In a test, one model found 7 of 13 known problems, and two others found 2 each. So the "nothing found" of some models proves nothing, and the places that they find are still useful.
- repolice must know which model did which look, at the moment when a worker asks. A job that waits cannot know it.
- A worker can stop, change or be slow, and the queue does not.
- The key of a model and its cost stay in the worker.

## What follows

- The server calls no model, reads no git and starts no worker.
- New work is a new name and a handler in the worker. It is not a new kind of job, a new container, a timer or a second way to sign in.
- The queue does not know which worker took a job, and knows no model. It only saves the name of the worker. `repolice-server` writes the model in the data of the job.
