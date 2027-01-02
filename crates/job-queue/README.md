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
| `take` | It locks the next job for a worker, of the names that the worker can do. With `Which`, only the jobs whose data has a part that the app gives, or only those without it. When none waits, it asks the app for a job to make: see below. A lock that ended frees its job, or ends it after its last attempt |
| `queue_of` | It gives the queue of a lock, and holds nothing |
| `locked` | It reads the job of a lock, and holds its row until the end of the transaction |
| `set_data` | It changes the data of a job that a worker has |
| `complete`, `fail` | They end a lock: with the result, or with an error. A job that failed comes back, until the number of attempts that it has |
| `release` | It frees the job of a worker that was cancelled. This is no failure, and no attempt |
| `open`, `remove` | They list the jobs that have no end, and delete some of them, also those that a worker has |
| `after`, `completed`, `failed` | They list the jobs that came after a job, those that have a result, and those that ended with none, by a part of their data |
| `pause`, `resume` | They stop and start a group of jobs of a queue, also the jobs that come later |
| `pause_queue`, `resume_queue`, `is_paused` | The same for a full queue |
| `view` | What a page shows: the jobs in parts, their number in each state, and how fast they end. `job-queue-board` is such a page |

Each function takes a connection, so an app can use more than one in its own transaction.

# A job that is made when a worker asks

Some work does not wait in a list: the app knows only when a worker asks if there is something to do. So `take` gets a
function of the app, the source. When no job waits, `take` asks it. It gives the job to make for this worker, or none. `take`
adds this job with its lock, so no other worker can take it, and from then on it is a job as each other one. A queue that is
paused asks no source. An app with no source gives `no_source`.

<!-- cargo-rdme end -->
