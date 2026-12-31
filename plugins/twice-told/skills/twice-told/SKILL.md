---
name: twice-told
description: Finds code that was written again under another name instead of reusing what the repository already has, and tells how to judge and merge it. Use before writing a new function, helper or constant, after a change and before its commit or review, and when asked to find duplicates, hidden redundancy or missed reuse. Reads C#, Go, TypeScript and Python.
license: MIT
compatibility: Needs git and a shell. Bundled executables for Linux x86_64, macOS and Windows x86_64.
---

# Twice Told

A second function that does what a first one already does shows in no name and no conflict. Look for it by what the code calls, not by what it is called.

## Before you write

Search for the distinctive part of what you are about to write: the library call, the pattern, the literal, the field it reads. `TryParseExact`, `/^[0-9a-f]{8}-/` or `"MAX_RETRIES"` finds the existing home; a guess at its name does not. Look where the project keeps shared code first. If something does the job, call it; if it nearly does, change it there when its other callers want the same.

## After you wrote

Run the script in this skill's folder from the root of the repository:

```bash
scripts/twice-told --since HEAD
```

Give the script's full path; in PowerShell or cmd use `scripts\twice-told.cmd`. Run it before each commit: a copy found afterwards costs a second change. The commit is where the work began: `HEAD` for what is not committed yet, `origin/main` for a whole branch. Files that git does not know yet are included. It lists only groups in which a changed line has a part, usually none.

Each line has five columns, separated by tabs: score, kind, name, places (`file:line | file:line`), and the code of the last place. The last line of the output counts files and functions; without it, the run failed. `0 files` means that nothing was read, not that nothing is repeated.

| Kind | Means |
|---|---|
| `function written out again` | a function exists, and its body stands elsewhere, inline or as another function |
| `same code in two functions` | the same statement or expression in two functions, with no function of its own yet |
| `same constant under two names` | one long value, declared twice |

For code, the score is how rare its names are: above 15 mostly worth a change, 6 to 10 often an idiom of the language. For a constant it is the length of the value divided by the number of places, so it says little: judge a constant by its reason, whatever its score.

## Judge each line

Read the places before deciding. Merge when both must change together: a rule, a format, a pattern, a limit that has one reason. Leave them apart when they are alike by chance, when the shared form would need a flag to tell its callers apart, or when a merge would make one module depend on another it may not use. A language idiom such as `if err != nil { return nil, err }` is no finding.

Usually apart:

- equal numbers or texts with different reasons: a retry count and a page size are not one constant because both are 5;
- a pair of opposite operations, such as read and write, and types that differ on purpose, such as two kinds of id;
- a test that states its expected value itself: taken from the product, it would agree with a wrong product;
- a line or two whose shared form needs more parameters than it saves lines.

The third copy settles a doubt. Two may be chance; three show a missing name.

When the project has a place for it, write down what was left apart and why, so that the next clean-up does not judge it again.

## Merge

First ask whether any copy is still needed. Deleting one is better than merging two.

1. Keep the one in the place every caller may depend on, under the name that says what it does; move it there if neither fits. Often that is beside the smaller function all copies call.
2. Compare the edges before replacing: empty and missing values, upper and lower case, culture and time zone, one character or all of them, order, and what is thrown. A value that is stored or sent, such as a hash, keeps its exact form.
3. Replace every place in the row, then delete what nobody calls, with its tests.
4. Where the code runs for every character, row or pair, time it before and after: the shared form can be the slower one.
5. Run the tests of the callers, then the script again: the row is gone.

Report what was merged, and what was left apart and why.

## A whole repository

Without `--since` it lists everything; expect hundreds of lines in a large repository. Work from the highest score down, one folder at a time with `--only <part of the path>`, and ask before a wide change.

| Option | Effect |
|---|---|
| `--since <commit>` | only groups a line changed after the commit has a part in |
| `--only <text>` | only files whose path contains the text; what lies outside is not compared |
| `--score <n>` | lowest score, default 6; constants are listed whatever their score |
| `--weight <n>` | smallest function body looked for, default 2 |
| `--tests` | test files too; without it `--only tests` reads nothing |

## What it does not see

It compares shape and knows no types. The same act in another shape, a loop against a library call, is not found, so an empty list does not prove that nothing is repeated. Two methods of one name on different types may look the same. Generated code is left out.
