<!-- cargo-rdme start -->

# What it is

A checkout of a repository that uses repolice: what git, cargo and pnpm say about its rules and its packages.

# What it refuses

- **The server and the network.** The caller sends the checks, or adds them to its queue: `repolice push` is one caller, and the
  worker next to the server is another, later.
- **A decision.** `repolice-core` has the words, and `repolice-server` has the tasks.

# What it exports

| `Repo` | What it does |
| --- | --- |
| `open` | It finds the packages of the checkout at a folder |
| `checks` | It gives each rule and package of the last commit, with their hashes of git |
| `product_hashes` | It gives the hash of each package without its tests: the test files, and the inline tests of Rust |
| `pairs` | It gives each rule and package |
| `batching` | It says which checks an AI does together |
| `sizes` | It gives each package or batch of packages, with its number of lines |
| `check_pushed` | It stops when no remote has the last commit: who does a check must be able to read it |

<!-- cargo-rdme end -->
