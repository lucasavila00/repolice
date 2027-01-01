# 3. repolice ends at a checked report

Date: 2027-01-01. Status: accepted. The code does not do this yet: [#20](https://github.com/lucasavila00/repolice/issues/20).

## Decision

**repolice is like an issue tracker with a filter.** It has a list of initial reports. A second check filters it to a list of checked reports. That list is the result of repolice.

**What happens to a checked report is not a part of repolice.** repolice does not correct code, open a pull request or write a GitHub issue.

**Only a new investigation closes a report.** No person and no agent closes one directly. There are two reasons for a new investigation:

- **The code changed.** The investigation looks at the open reports of this package again, and closes those that are not true now.
- **The repository has an answer to the report.** This is how to close a report and not correct it. The answer is a text in the git of the repository, and says why the code is right as it is. The investigation reads it, and closes the report when the answer is good.

## Why

- To find a problem and to correct it are two different works, with different models, prices and people.
- A review that only says "right" or "wrong" is small, and easy to compare with another one.
- Each team has its own way to correct code and to write issues.

## What follows

- The answer of a review task is right or wrong, with the reason. It has no link.
- Any agent can read the checked reports, and do what its person wants with them.
- There is no tool and no button to close a report.
- An answer is in git, so a pull request shows it, and people can discuss it there.
- A report that no investigation closed stays open.
