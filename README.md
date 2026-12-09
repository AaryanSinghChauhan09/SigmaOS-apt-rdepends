# SigmaOS-apt-rdepends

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

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
