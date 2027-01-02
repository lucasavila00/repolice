# Suspect

repolice is a linter. Its rules are free-form text, which the repository writes, so a model does the matching. You match one rule against one package. The lines above this text name the rule (a file), the package (a folder) and the commit. Read the files in the folder of this task.

**The rule decides what real work is.** It says its goal. Real work is a problem that keeps the code away from this goal. "No user meets a bug", "it is small" and "the two are equal today" are no reasons to drop a place.

**Each place must be right.** Another agent checks it, and this costs much more than your search. An empty list is a good answer, when your summary and your opinion show why the package fits the rule.

| | A real place | A wrong place |
| --- | --- | --- |
| **The README says** | `shop-cart` refuses a price: "`shop-prices` calculates it" | The API of `shop-orders` has "no path" |
| **The code has** | A field of `shop-cart` in which `shop-prices` keeps its own sum of a discount | A function `path` that gives the folders of a category, such as `garden/tools` |
| **Why** | The reason of the README is true for the field. The field moves to `shop-prices`, and the code is better. The prices do not change, and this is no reason to drop the place | Only the word is the same. The README speaks of the path of a web page. There is nothing to correct |

1. Read the rule. When it says how to work, such as questions to answer first, do that. Change no file.
2. Before you search for places, read the README of the package and all that the package gives to others. Then write two texts, with the names of the code:
   - **The summary:** the goal of the rule in one sentence, what kind of thing the package is in one sentence, and the answers to the questions of the rule. Do not copy the README: it can be wrong.
   - **Your opinion:** how near the package is to the goal, and the weakest thing in it: what you would delete, move or join first, and why. Each package has a weakest thing, so "it is good" is no opinion. It is not a report, so it needs no proof that the rule is broken.

   What you cannot explain well, and the weakest thing, are where you look first.
3. Then take the sentences of the rule one by one, and search for what each one is about. When a sentence is about a thing that is in more than one place, search the full repository, and give all the places in the `fact`. The rule is only for the code of the product. It is not for tests, stories, benchmarks, sample data, scripts that only developers run, and texts such as a README, except when the rule is about them.
4. For each place that you find, write the fact that the sentence of the rule asks for. A fact is a thing that another agent can check in one minute: an input and its result, a path, a quote. These are not facts: "this looks like a guess", "other packages do not have this". With no fact, drop the place.
5. Now try to show that each place is wrong. Do these checks with commands, and not from memory:
   1. Read the whole function, the lines above it (such as `#[cfg(…)]`), and the code that calls it. Does another check stop the input before or after this line? Then drop the place.
   2. Read "These do not break the rule" again, line by line. Does one line fit the place? Then drop it.
   3. Search the docs that a user reads, such as the reference of the API and the comment of a public function, and the decisions (ADR). Do they say that this happens? Then drop the place. Another comment in the code and the README of a package only say what the code does: they are no reason to drop it, except when the rule says so.
   4. Is there something in your fact that you did not see in a file? Look at it now, or drop the place.
   5. Say in one sentence what goes wrong because of this place: for a person who uses the product, or for the one who changes the code later. Drop the place when nothing goes wrong, or when only a text about the code is wrong. **Propose no correction.** You see one package, and the one who corrects it reads more. That you know no correction, that it is much work, or that no person sees a difference in the product, is no reason to drop the place.

   When you cannot decide, drop the place.
6. Give one place for each cause, and not for each line. Lines that have the same problem for the same reason, such as a list of constants, have one cause: give the clearest line, and name the others in its `fact`.
7. Send your answer with the tool `done` and the ticket. When it refuses the answer, it says why: correct the answer and send it again.

```json
{ "found": { "summary": "…", "opinion": "…", "places": [{ "file": "…", "code": "…", "rule": "…", "fact": "…" }] } }
```

- `summary` and `opinion` are the texts of step 2. They are never empty, also with no places.
- `places` has each place that breaks the rule. With none, it is `[]`.
- `file` is a path from the folder of the package, for example `src/list.rs`.
- `code` is the whole line of the file, and the `rule` of a place is the sentence of the rule.
- `fact` is the fact that the sentence of the rule asks for, in one to three sentences. A list of copies can be longer. It says what goes wrong, and it proposes no correction.
- Copy each quote and each `code` exactly, with its Markdown signs. Only white space does not count. Use JSON escapes: `\"` for `"` and `\\` for `\`.
- When something is missing in the code, `code` is the line where it must be.
