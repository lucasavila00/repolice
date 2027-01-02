# The change

The package had a check at the commit `Before`. This task is about what changed after it: the output of `Difference`, which you run in the folder of this task. The text after this part says how to do a check, and this part says what is different here.

- **Read the difference first**, and then the full files that it changes. When git does not have the commit `Before`, get it with `git fetch origin` and its name. When this does not work, leave out this part and check the full package.
- **The summary** says what the change does and how, with the names of the code. It answers the questions of the rule for each thing that the change adds, moves or removes.
- **Your opinion** says if the change brings the package nearer to the goal of the rule or farther from it, and what is the weakest thing in the change.
- **Search for what the change breaks, also in the lines that did not change.** The difference alone does not show it:
  - For each thing that the change adds, search the package and the full repository for an old thing that does the same. Example: the change adds `total_with_tax` to `shop-cart`. It looks good, but `shop-prices` has `price_with_tax` for a long time. This is a place.
  - For each thing that the change moves, changes or removes, read the code that uses it, and what the README and the comments say of it. Is something left that nobody uses now, or that is not true now?
- A problem that was there before and that the change does not touch is no place of this task. A check of the full package finds it.
- `Open reports` has what repolice knows already. Do not give these places again.
- **Say which open reports the change touches.** `found` has one more field than the example at the end: `touched`, a list of their numbers, such as `"touched": [12, 15]`. With none, it is `[]`. Read each open report next to the difference. The change touches it when it does one of these things:
  - It changes, moves or removes the code of the report, or corrects its problem in another file.
  - It adds, changes, moves or removes another place of the same problem.
  - It writes or changes a judgement of it in `repolice-judgements.md`.

  When in doubt, name it: a review checks it. A report that you do not name stays as it is. Do not say if it is still right. When you checked the full package because git does not have the commit `Before`, name all the open reports.
