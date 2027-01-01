// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
#![deny(clippy::all)]
//! apt-rdepends — recursive dependency walker over apt-cache output.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use sigmaos_apt_rdepends::{render, walk, ArdError, PkgDb, Relation, WalkOpts};

const USAGE: &str = "usage: apt-rdepends [options] <package>...\n\
\x20  -r, --reverse        reverse dependencies (who needs this)\n\
\x20  -f, --follow=LIST    relations to follow, comma-separated\n\
\x20                        (pre-depends,depends,recommends,suggests,\n\
\x20                        conflicts,breaks,enhances,provides)\n\
\x20                        default: depends\n\
\x20      --depth=N        maximum recursion depth (0 = unlimited)\n\
\x20      --no-provides    do not resolve virtual Provides names\n\
\x20      --avail=FILE     read apt-cache dumpavail output from FILE\n\
\x20                        (default: run `apt-cache dumpavail`)\n\
\x20      --json           emit machine-readable JSON output\n\
\x20  -h, --help           this help\n\
\x20  -V, --version        print version\n";

fn json_escape(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn main() -> ExitCode {
    let mut opts = WalkOpts::default();
    let mut avail_file: Option<PathBuf> = None;
    let mut json = false;
    let mut pkgs: Vec<String> = Vec::new();

    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "-h" || a == "--help" {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        } else if a == "-V" || a == "--version" {
            println!("apt-rdepends {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        } else if a == "--json" {
            json = true;
        } else if a == "-r" || a == "--reverse" {
            opts.reverse = true;
        } else if a == "-f" || a == "--follow" {
            i += 1;
            let Some(v) = args.get(i) else {
                eprintln!("apt-rdepends: --follow requires a value");
                return ExitCode::from(2);
            };
            opts.relations = parse_relations(v);
            if opts.relations.is_empty() {
                eprintln!("apt-rdepends: no valid relations in {v:?}");
                return ExitCode::from(2);
            }
        } else if let Some(v) = a.strip_prefix("--follow=") {
            opts.relations = parse_relations(v);
            if opts.relations.is_empty() {
                eprintln!("apt-rdepends: no valid relations in {v:?}");
                return ExitCode::from(2);
            }
        } else if let Some(v) = a.strip_prefix("--depth=") {
            match v.parse::<usize>() {
                Ok(n) => opts.max_depth = n,
                Err(_) => {
                    eprintln!("apt-rdepends: bad depth {v:?}");
                    return ExitCode::from(2);
                }
            }
        } else if a == "--no-provides" {
            opts.follow_provides = false;
        } else if let Some(v) = a.strip_prefix("--avail=") {
            avail_file = Some(PathBuf::from(v));
        } else if a.starts_with('-') {
            eprintln!("apt-rdepends: unknown option {a}");
            eprint!("{USAGE}");
            return ExitCode::from(2);
        } else {
            pkgs.push(a.clone());
        }
        i += 1;
    }

    if pkgs.is_empty() {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    }

    let text = match load_avail(avail_file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("apt-rdepends: {e}");
            return ExitCode::FAILURE;
        }
    };
    let db = match PkgDb::parse(&text) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("apt-rdepends: {e}");
            return ExitCode::FAILURE;
        }
    };

    match walk(&db, &pkgs, &opts) {
        Ok(nodes) => {
            if json {
                let items: Vec<String> = nodes
                    .iter()
                    .map(|n| {
                        let ver = n
                            .version
                            .as_deref()
                            .map(json_escape)
                            .unwrap_or_else(|| "null".to_string());
                        let via: Vec<String> = n
                            .via
                            .iter()
                            .map(|r| json_escape(&format!("{r:?}")))
                            .collect();
                        format!(
                            "{{\"package\":{},\"version\":{ver},\"depth\":{},\"via\":[{}],\"repeated\":{}}}",
                            json_escape(&n.name),
                            n.depth,
                            via.join(","),
                            n.repeated
                        )
                    })
                    .collect();
                println!("{{\"nodes\":[{}]}}", items.join(","));
            } else {
                print!("{}", render(&nodes));
            }
            ExitCode::SUCCESS
        }
        Err(ArdError::UnknownPackage(p)) => {
            eprintln!("apt-rdepends: {p} is not in the package database");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("apt-rdepends: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse_relations(s: &str) -> Vec<Relation> {
    s.split(',')
        .filter_map(|t| Relation::parse(t.trim()))
        .collect()
}

fn load_avail(file: Option<PathBuf>) -> Result<String, String> {
    match file {
        Some(p) => fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display())),
        None => {
            let out = Command::new("apt-cache")
                .arg("dumpavail")
                .output()
                .map_err(|e| format!("cannot run apt-cache dumpavail: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "apt-cache dumpavail failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            String::from_utf8(out.stdout).map_err(|e| format!("non-utf8 avail data: {e}"))
        }
    }
}
