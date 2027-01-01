<!-- cargo-rdme start -->

# What it is

The page of `job-queue`, like Bull Board: the jobs of each queue, how fast they end, and the JSON of each one.

# What it refuses

- **What a job means.** It knows a queue, a name, a state and JSON. An app that wants its own words makes its own page.
- **A change.** It only reads.
- **The sign-in and the routes.** The app decides who sees the page, and puts it in its own one.

# What it exports

| Item | What it does |
| --- | --- |
| `board` | The list: the filters, the numbers, the chart and the jobs in parts. `Look` is its query string |
| `job` | One job with its times, its data and its result |
| `STYLE` | The CSS of the two. Put it in the page |

The list gets its new numbers each five seconds.

<!-- cargo-rdme end -->
