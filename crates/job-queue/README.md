<!-- cargo-rdme start -->

# What it is

A job queue in Postgres, like BullMQ. A job has a name and JSON data. A worker takes it, and ends it with a JSON result.

# What it refuses

**What a job means.** The crate reads no data and no result. An app builds its own rules on these functions.

# What it exports

| Function | What it does |
| --- | --- |
| `migrate` | It makes the tables |
| `add` | It adds jobs. A key that the queue has is not added again |
| `replace` | It puts a new job in the place of one that waits, with the same number |
| `take` | It locks the next job for a worker. A lock that ended frees its job |
| `locked` | It reads the job of a lock, and holds its row until the end of the transaction |
| `set_data` | It changes the data of a job that a worker has |
| `complete`, `fail` | They end a lock: with the result, or with an error. A job that failed comes back, until `MOST_FAILURES` attempts |
| `release` | It frees the job of a worker that was cancelled. This is no failure, and no attempt |
| `open`, `remove` | They list the jobs that have no end, and delete those that no worker has |
| `after`, `completed` | They list the jobs that came after a job, and those that have a result, by a part of their data |
| `pause`, `resume` | They stop and start a group of jobs of a queue, also the jobs that come later |
| `pause_queue`, `resume_queue`, `is_paused` | The same for a full queue |
| `view` | What a page shows: the jobs in parts, their number in each state, and how fast they end. `job-queue-board` is such a page |

Each function takes a connection, so an app can use more than one in its own transaction.

<!-- cargo-rdme end -->
