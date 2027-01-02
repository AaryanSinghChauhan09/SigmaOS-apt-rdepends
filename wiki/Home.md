# SigmaOS-apt-rdepends

apt-rdepends(1)-compatible recursive dependency walker

**Status:** Implemented · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `apt-rdepends`, `sigmaos-apt-rdepends`
- **Depends on:** none declared
- **Test evidence:** `10 unit tests + CLI smoke tests; cargo test green; tests/build-deb.sh: dpkg-deb pack + --help`
- **Next milestone:** installed-status checking via dpkg status, --state-follow

## Overview

apt-rdepends(1)-compatible recursive dependency walker for the SigmaOS
Debian-compat layer. Parses `apt-cache dumpavail`/`apt-cache show` deb822
output into a package database, extracts dependency fields
(`Pre-Depends`/`Depends`/`Recommends`/`Suggests`/`Conflicts`/`Breaks`/
`Enhances`/`Provides`), and walks the graph forward or reverse with
cycle detection and depth limiting.

Category: system
Kind: command
Language: Rust

## Usage

```sh
apt-rdepends bash                 # what bash needs
apt-rdepends -r libc6             # what needs libc6
apt-rdepends -f depends,recommends -d 3 bash
apt-rdepends --avail=pools.txt bash   # offline data source
```

## Packaging

`scripts/build-deb.sh` builds the binary with cargo and packs it as
`sigmaos-apt-rdepends_<ver>_<arch>.deb` via `dpkg-deb` for the SigmaOS
Debian overlay (`SigmaOS-pkgs-deb`, suite `trixie-sigmaos`). The binary
installs as `/usr/bin/sigmaos-apt-rdepends` — deliberately **not**
`/usr/bin/apt-rdepends` — so it cannot collide with devscripts. Depends:
`apt` (queries `apt-cache`). `tests/build-deb.sh` verifies the package.
Flags: `--debug`, `--output=DIR`, `--version=VER` (default `0.1.0-1`
from `Cargo.toml`).

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## What's next

- Declared next milestone: installed-status checking via dpkg status, --state-follow
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-apt-rdepends)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
