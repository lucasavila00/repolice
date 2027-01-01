# 3. repolice ends at a checked report

Date: 2027-01-01. Status: accepted.

## Decision

**repolice is like an issue tracker with a filter.** It has a list of initial reports. A second check filters it to a list of checked reports. That list is the result of repolice.

**What happens to a checked report is not a part of repolice.** repolice does not correct code, open a pull request or write a GitHub issue.

**Only a new investigation closes a report.** No person and no agent closes one directly. There are two reasons for a new investigation:

- **The code changed**, for example with a correction. This needs no other text. Each change of a package adds a check, as before. Its review looks at the open reports of this package again, and closes those that are not true now.
- **The repository has a judgement of the report.** This is how to close a report and not correct it. A judgement is a text that says why the code is right as it is. It is in the file `repolice-judgements.md` of the package, so it is a change of the package too. The review reads it, and closes the report when the judgement is good.

**The repository that uses repolice has two things in its git: its rules and its judgements.** The reports are in the database of repolice.

## Why

- To find a problem and to correct it are two different works, with different models, prices and people.
- A review that only says "right" or "wrong" is small, and easy to compare with another one.
- Each team has its own way to correct code and to write issues.

## What follows

- The answer of a review task is right, wrong or closed, with the reason. It has no link.
- A wrong report stops nothing: to find it is the work of the review. It stays in the database, and does not come back until its line or the sentence of the rule changes.
- A judgement has no number of a report. It names the rule and quotes the line, so a person who reads the repository understands it, and a new database changes nothing.
- Any agent can read the checked reports, and do what its person wants with them.
- There is no tool and no button to close a report.
- A judgement is in git, so a pull request shows it, and people can discuss it there.
- A report that no investigation closed stays open.
