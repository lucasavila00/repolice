<!-- cargo-rdme start -->

# What it is

A checkout of a repository that uses repolice: what git, cargo and pnpm say about its rules and its packages.

# What it refuses

- **The server and the network.** The caller sends the checks, or adds them to its queue: `repolice push` is one caller, and the
  server can be another.
- **A decision.** `repolice-core` has the words, and says what an answer needs.

# What it exports

| `Repo` | What it does |
| --- | --- |
| `open` | It finds the packages of the checkout at a folder |
| `checks` | It gives each rule and package of the last commit, with their hashes of git |
| `check_pushed` | It stops when no remote has the last commit: who does a check must be able to read it |
| The others | The commands that keep their results as files in git use them |

<!-- cargo-rdme end -->
