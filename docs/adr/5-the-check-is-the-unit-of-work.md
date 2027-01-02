# 5. The check is the unit of work

Date: 2027-01-02. Status: accepted.

## Decision

**A check is one rule and one package.** It is the unit of all the work of repolice: one cell of the grid.

**One AI does one stage of a check.** The stages are the look, the first review, the second review and the decision. In each stage, `take` gives an AI all that waits for that check, so a reviewer gets all its waiting reports.

**A batch is more than one check for one AI, and never a part of a check.** `repolice.json` says which checks belong together ("batching"). Each check keeps its own task and its own answer.

**Each number of the remaining work counts checks.** The number of reports is a detail in the small text, and never a counter next to one that counts checks.

**A check can be in more than one stage.** A package can change while its reports wait for a review: it then waits for a look too. So the numbers of the stages do not add up to the number of checks, and the page says so.

## Why

- The page had checks in the first stage and reports in the others. 92 and 150 next to each other looked like one scale, and no person could compare them.
- The number of checks says how many times an AI must work. The number of reports does not: one reviewer reads the code of a package once, for one report or for eleven.
- An AI that gets all the reports of a check sees those that are the same problem.

## What follows

- A check can have two review tasks in the queue: a look finds more places while the first review waits. `take` gives the two to the same AI. When an AI already has the first one, another AI can get the new one.
- A new stage has the same signs in the grid: it waits, or an AI does it now.
- After the decision, the work is for the repository and not for repolice ([ADR 3](3-repolice-ends-at-a-checked-report.md)). The page shows it as checks too, so that its number compares with the others, but a check is not its unit of work: the repository chooses how to report and correct it.
- A report can be right and maybe corrected: its code or its rule changed after the last review, and no look read it yet. The pages say so. Only the next look and its review close it.
- The list of the reports, the numbers of "What to correct now" and the details that a button shows count reports: they are about the result, and not about the work that is left.
