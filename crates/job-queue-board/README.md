<!-- cargo-rdme start -->

# What it is

The data of a page of `job-queue`, like Bull Board: the jobs of each queue, how fast they end, and the JSON of each one.
The React components of `packages/repolice-web/src/board` draw it.

# What it refuses

- **What a job means.** It knows a queue, a name, a state and JSON. An app that wants its own words makes its own page.
- **A change.** It only reads. The app stops and starts a queue, with `pause_queue` and `resume_queue` of `job-queue`.
- **The sign-in and the routes.** The app decides who sees the page.

# What it exports

| Item | What it does |
| --- | --- |
| `board` | The list: the filters, the numbers, the jobs that ended in the last two hours, and one part of the jobs. `Look` is its query string |
| `job` | One job with its times, its data and its result |

Each type has its TypeScript (`ts-rs`).

<!-- cargo-rdme end -->
