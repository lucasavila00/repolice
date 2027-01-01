# 3. repolice ends at a checked report

Date: 2027-01-01. Status: accepted. The code does not do this yet: [#20](https://github.com/lucasavila00/repolice/issues/20).

## Decision

**repolice is like an issue tracker with a filter.** It has a list of initial reports. A second check filters it to a list of checked reports. That list is the result of repolice.

**What happens to a checked report is not a part of repolice.** repolice does not correct code, open a pull request, write a GitHub issue or close a report.

## Why

- To find a problem and to correct it are two different works, with different models, prices and people.
- A review that only says "right" or "wrong" is small, and easy to compare with another one.
- Each team has its own way to correct code and to write issues.

## What follows

- The answer of a review task is right or wrong, with the reason. It has no link.
- Any agent can read the checked reports, and do what its person wants with them.
- repolice does not know if somebody corrected the code.
