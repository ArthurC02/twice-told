# Twice Told

A plugin for coding agents. It finds code that was written again under another name instead of reusing what the repository already has, and tells the agent how to judge and merge it. It reads C#, Go, TypeScript and Python.

Two functions that do the same under different names show in no conflict and no search by name. Agents write them often, because they do not know what is already there.

## What is in it

- **The skill** `twice-told`: what to search for before writing a function, when to run the check, which findings to merge and which to leave apart, and what to compare before replacing one with the other.
- **The skill** `second-thoughts`: seven questions about what a change leads to (how much it reads, how long it waits, who closes what, what happens twice or halfway), the same for every language and library.
- **The executable** the skill runs, already compiled for Linux x86_64, macOS and Windows x86_64. It needs `git` and no Rust, sends nothing anywhere and changes no file.

## Install

It is an [Agent Plugins](https://agent-plugins.org/specification) 1.0 package in `plugins/twice-told`. In Claude Code: `/plugin install twice-told --marketplace ArthurC02/twice-told`. From a checkout of this repository:

| Agent | Command |
|---|---|
| Claude Code | `claude plugin marketplace add <checkout>`, then `claude plugin install twice-told@twice-told` |
| Codex | `codex plugin marketplace add <checkout>`, then `codex plugin add twice-told@twice-told` |
| GitHub Copilot CLI | `copilot --plugin-dir <checkout>/plugins/twice-told` |
| Antigravity | `agy plugin install <checkout>/plugins/twice-told` |
| Any agent that reads [Agent Skills](https://agentskills.io) | copy the folders under `plugins/twice-told/skills` into its skills folder |

## How well it works

Measured on 2026-12-30 on two repositories, with the prototype that became version 0.1.0.

- 687 C# files in 0.8 seconds; 938 Go, TypeScript and Python files in 1.4 seconds.
- 25 past commits of the second repository replayed with `--since`: 19 lines in all, and 18 commits with none. In an earlier run of the same commits one reader judged 23 lines, and about six in ten worth acting on.
- 141 places changed in one clean-up of repeated C# code, callers included: it points at 60, a type-aware tool at 87. It knows no types and does not see the same act in another shape.

## Develop

`engine/` holds the Rust source. `cargo test` runs the tests; `engine/build.sh` builds the three executables on one machine (it needs [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild) with Zig, and a Windows linker named by `WINDOWS_LINKER`), and `engine/build.sh --check` tells whether the bundled ones match the source. After a change of dependencies, `node engine/notices.mjs` writes their licence notices again. The version stands in `engine/Cargo.toml` and in both `plugin.json` files.

## Licence

MIT. The bundled parsers are [tree-sitter](https://github.com/tree-sitter) grammars under the MIT licence; [THIRD-PARTY-NOTICES](plugins/twice-told/THIRD-PARTY-NOTICES.md) lists every package in the executables.
