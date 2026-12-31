---
name: second-thoughts
description: Seven questions about a change that hold in every language and framework - how much it reads, how long it waits, who owns what it opens, what happens twice or halfway, who may ask, and what need not exist. Use after writing or changing code that reads data, calls another system, opens a resource, stores something or adds a type or layer, and before its commit.
license: MIT
---

# Second Thoughts

Ask these of the change you just made, not of the whole repository. Each asks for a consequence, so the answer is yours to find in the language and library at hand.

First read what the project already decided: its agent instructions, its linter settings, and how the nearest similar code does it. A limit written there wins over your habit.

1. **How much?** With a hundred times the data, how many rows, bytes or tasks does this hold or start at once? Name what bounds it: a page, a stream, a cap, or a key that can match only a few. "It is small today" is no bound.
2. **How long?** If the other side never answers, who waits, and what ends the wait? While it waits, does it hold a thread, a lock or a transaction that others need?
3. **Whose?** Who creates each connection, client, file or task, who shares it, and who closes it when something fails halfway? What is costly to make is made once and shared.
4. **Twice?** If this runs again, after a retry, a double click or a restart, or beside itself, is the result still right?
5. **Halfway?** If it stops after any one step, what is left behind, and who notices? An error that is caught and dropped is noticed by nobody.
6. **From whom?** Which values come from outside, and what can they make this do? What does the answer, the log or the error show to somebody who should not see it?
7. **What for?** Take away each new type, layer, option and parameter in turn: who would notice? If nobody, take it away.

## What to do with an answer

- An answer you can point at in the code is enough; go on. Do not add a guard for what cannot happen.
- No answer: change the code if the change is yours and small. If the right bound is the owner's to choose, choose a safe one and say so.
- When a question does not apply, skip it. Most changes meet two or three.

Report only what you changed for these questions and what you left open, one line each.
