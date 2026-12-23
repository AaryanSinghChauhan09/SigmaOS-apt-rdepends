# AGENTS.md — SigmaOS-apt-rdepends

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; feature branches only for work needing tests.
- Tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- `apt-rdepends`-compatible recursive dependency walker: deb822
  `apt-cache dumpavail`/`apt-cache show` stanza parsing, dependency-field
  grammar (comma entries, `|` alternatives, `(version)` constraints,
  `[arch]`/`<profile>` qualifiers, `:any`/`:native` suffixes), BFS graph
  walk with cycle marking, `-r` reverse index, `-f/--follow` relation
  selection (pre-depends/depends/recommends/suggests/conflicts/breaks/
  enhances/provides), `--depth` limit, `Provides:` virtual resolution,
  `--avail FILE` offline data source (default `apt-cache dumpavail`).

## Repository Skill

- Read `.agents/skills/sigmaos-apt-rdepends-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
