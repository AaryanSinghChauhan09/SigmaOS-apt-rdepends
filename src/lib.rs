//! apt-rdepends(1)-compatible recursive dependency walker.
//!
//! Parses `apt-cache dumpavail`/`apt-cache show` deb822 output into a
//! package database, extracts dependency fields (`Depends`,
//! `Recommends`, `Suggests`, `Conflicts`, ...), and recursively walks
//! the dependency graph — forward (what a package needs) or reverse
//! (what needs a package) — with cycle detection and depth limiting.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Errors produced by parsing and lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArdError {
    /// Malformed field line in the avail stream.
    BadField(usize, String),
    /// Package not present in the database.
    UnknownPackage(String),
}

impl fmt::Display for ArdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArdError::BadField(line, text) => write!(f, "line {}: bad field {:?}", line + 1, text),
            ArdError::UnknownPackage(p) => write!(f, "package not found: {p}"),
        }
    }
}

impl std::error::Error for ArdError {}

// ---------------------------------------------------------------------
// deb822 stanza parsing (same shape as apt-cache dumpavail output)
// ---------------------------------------------------------------------

/// One package record from the avail stream.
#[derive(Debug, Clone, Default)]
pub struct Package {
    /// Ordered field name → unfolded value.
    pub fields: Vec<(String, String)>,
}

impl Package {
    /// First value for `field` (case-insensitive).
    pub fn get(&self, field: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(field))
            .map(|(_, v)| v.as_str())
    }

    /// Package name (`Package:` field).
    pub fn name(&self) -> Option<&str> {
        self.get("Package")
    }

    /// Version (`Version:` field).
    pub fn version(&self) -> Option<&str> {
        self.get("Version")
    }
}

/// Parse an `apt-cache dumpavail`/`apt-cache show` stream into records.
/// Continuation lines (leading space/tab) unfold onto the last field.
pub fn parse_avail(text: &str) -> Result<Vec<Package>, ArdError> {
    let mut pkgs = Vec::new();
    let mut cur = Package::default();
    let mut last: Option<usize> = None;
    for (i, raw) in text.lines().enumerate() {
        if raw.trim().is_empty() {
            if !cur.fields.is_empty() {
                pkgs.push(std::mem::take(&mut cur));
            }
            last = None;
            continue;
        }
        if raw.starts_with(' ') || raw.starts_with('\t') {
            match last {
                Some(idx) => {
                    let v = cur.fields[idx].1.clone();
                    cur.fields[idx].1 = format!("{v} {}", raw.trim());
                }
                None => return Err(ArdError::BadField(i, raw.to_string())),
            }
            continue;
        }
        match raw.split_once(':') {
            Some((k, v)) if !k.trim().is_empty() => {
                cur.fields
                    .push((k.trim().to_string(), v.trim().to_string()));
                last = Some(cur.fields.len() - 1);
            }
            _ => return Err(ArdError::BadField(i, raw.to_string())),
        }
    }
    if !cur.fields.is_empty() {
        pkgs.push(cur);
    }
    Ok(pkgs)
}

/// Package database: name → records (multiple versions possible).
#[derive(Debug, Default)]
pub struct PkgDb {
    /// name → package records.
    pub by_name: BTreeMap<String, Vec<Package>>,
}

impl PkgDb {
    /// Build a db from parsed packages.
    pub fn from_packages(pkgs: Vec<Package>) -> Self {
        let mut db = PkgDb::default();
        for p in pkgs {
            if let Some(n) = p.name() {
                db.by_name.entry(n.to_string()).or_default().push(p);
            }
        }
        db
    }

    /// Parse an avail stream directly into a db.
    pub fn parse(text: &str) -> Result<Self, ArdError> {
        Ok(Self::from_packages(parse_avail(text)?))
    }

    /// All records for `name` (any version).
    pub fn get(&self, name: &str) -> Option<&[Package]> {
        self.by_name.get(name).map(|v| v.as_slice())
    }

    /// First record for `name`.
    pub fn first(&self, name: &str) -> Option<&Package> {
        self.by_name.get(name).and_then(|v| v.first())
    }
}

// ---------------------------------------------------------------------
// dependency field parsing
// ---------------------------------------------------------------------

/// Dependency relation fields apt-rdepends can follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Relation {
    /// `Pre-Depends`
    PreDepends,
    /// `Depends`
    Depends,
    /// `Recommends`
    Recommends,
    /// `Suggests`
    Suggests,
    /// `Conflicts`
    Conflicts,
    /// `Breaks`
    Breaks,
    /// `Enhances`
    Enhances,
    /// `Provides` (virtual packages)
    Provides,
}

impl Relation {
    /// All followable relations in canonical order.
    pub const ALL: [Relation; 8] = [
        Relation::PreDepends,
        Relation::Depends,
        Relation::Recommends,
        Relation::Suggests,
        Relation::Conflicts,
        Relation::Breaks,
        Relation::Enhances,
        Relation::Provides,
    ];

    /// Field name in the package record.
    pub fn field(self) -> &'static str {
        match self {
            Relation::PreDepends => "Pre-Depends",
            Relation::Depends => "Depends",
            Relation::Recommends => "Recommends",
            Relation::Suggests => "Suggests",
            Relation::Conflicts => "Conflicts",
            Relation::Breaks => "Breaks",
            Relation::Enhances => "Enhances",
            Relation::Provides => "Provides",
        }
    }

    /// Parse a relation name (case-insensitive, `-`/`_` tolerant).
    pub fn parse(s: &str) -> Option<Self> {
        let norm = s.to_ascii_lowercase().replace('_', "-");
        Relation::ALL.iter().copied().find(|r| {
            r.field().to_ascii_lowercase() == norm
                || r.field().to_ascii_lowercase().replace('-', "_") == norm
        })
    }
}

/// A package name found inside a dependency field — alternatives are
/// returned as a set (any one satisfies; the walker tries each).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepEdge {
    /// Relation this edge came from.
    pub relation: Relation,
    /// Alternative package names for this dependency entry.
    pub alternatives: Vec<String>,
    /// Version constraint text (informational).
    pub constraint: Option<String>,
    /// `[arch]` qualifier, if present.
    pub arches: Vec<String>,
}

/// Extract package names from a dependency field value.
/// Handles `a, b (>= 1) | c [amd64] <nocheck>` syntax: commas split
/// entries, `|` splits alternatives, version `(…)` and qualifiers
/// `[…]`/`<…>` are captured but names stay clean.
pub fn parse_dep_field(relation: Relation, value: &str) -> Vec<DepEdge> {
    let mut edges = Vec::new();
    for entry in split_commas(value) {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let mut alts = Vec::new();
        let mut constraint = None;
        let mut arches = Vec::new();
        // split top-level alternatives on '|'
        for part in split_pipe(entry) {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            // strip trailing qualifiers
            let mut p = part.to_string();
            loop {
                if p.ends_with(']') {
                    if let Some(o) = p.rfind('[') {
                        arches.extend(
                            p[o + 1..p.len() - 1]
                                .split_whitespace()
                                .map(|t| t.to_string()),
                        );
                        p = p[..o].trim().to_string();
                        continue;
                    }
                }
                if p.ends_with('>') {
                    if let Some(o) = p.rfind('<') {
                        p = p[..o].trim().to_string();
                        continue;
                    }
                }
                break;
            }
            // version constraint in parens
            if let Some(op) = p.find('(') {
                if p.ends_with(')') {
                    constraint = Some(p[op + 1..p.len() - 1].trim().to_string());
                    p = p[..op].trim().to_string();
                }
            }
            // :any / :native suffix
            for suf in [":any", ":native"] {
                if let Some(stripped) = p.strip_suffix(suf) {
                    p = stripped.trim().to_string();
                }
            }
            // virtual package version like "foo (= 1.0)" handled above;
            // epoch/version inside name position is not valid — keep as-is.
            if !p.is_empty() && !p.starts_with('(') {
                alts.push(p);
            }
        }
        if !alts.is_empty() {
            edges.push(DepEdge {
                relation,
                alternatives: alts,
                constraint,
                arches,
            });
        }
    }
    edges
}

fn split_commas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    out
}

fn split_pipe(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '|' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    out
}

/// All dependency edges of a package record for the given relations.
pub fn edges_of(pkg: &Package, relations: &[Relation]) -> Vec<DepEdge> {
    let mut out = Vec::new();
    for r in relations {
        if let Some(v) = pkg.get(r.field()) {
            out.extend(parse_dep_field(*r, v));
        }
    }
    out
}

// ---------------------------------------------------------------------
// graph walking
// ---------------------------------------------------------------------

/// One node in the resolved dependency tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Package name.
    pub name: String,
    /// Version of the resolved record (first match).
    pub version: Option<String>,
    /// Depth from the root (root = 0).
    pub depth: usize,
    /// Relation(s) that led here.
    pub via: Vec<Relation>,
    /// True when this package was already visited (cycle/back-edge).
    pub repeated: bool,
}

/// Options controlling the walk.
#[derive(Debug, Clone)]
pub struct WalkOpts {
    /// Relations to follow.
    pub relations: Vec<Relation>,
    /// Maximum depth (0 = unlimited).
    pub max_depth: usize,
    /// Reverse mode: walk "who depends on X" instead of "what X needs".
    pub reverse: bool,
    /// Include virtual `Provides` resolution.
    pub follow_provides: bool,
}

impl Default for WalkOpts {
    fn default() -> Self {
        WalkOpts {
            relations: vec![Relation::Depends],
            max_depth: 0,
            reverse: false,
            follow_provides: true,
        }
    }
}

/// Reverse index: package name → set of packages that reference it.
fn build_reverse_index(db: &PkgDb, relations: &[Relation]) -> BTreeMap<String, BTreeSet<String>> {
    let mut rev: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (name, recs) in &db.by_name {
        for rec in recs {
            for e in edges_of(rec, relations) {
                for alt in &e.alternatives {
                    rev.entry(alt.clone()).or_default().insert(name.clone());
                }
            }
        }
    }
    rev
}

/// Forward neighbors of `name`: dependency names it points to.
fn forward_neighbors(
    db: &PkgDb,
    provides: &BTreeMap<String, Vec<String>>,
    name: &str,
    opts: &WalkOpts,
) -> Vec<(String, Vec<Relation>)> {
    let mut out: BTreeMap<String, BTreeSet<Relation>> = BTreeMap::new();
    if let Some(recs) = db.get(name) {
        for rec in recs {
            for e in edges_of(rec, &opts.relations) {
                for alt in &e.alternatives {
                    out.entry(alt.clone()).or_default().insert(e.relation);
                }
            }
        }
    }
    // Provides resolution: virtual names map to their providers
    if opts.follow_provides {
        for (vname, providers) in provides {
            if out.contains_key(vname) {
                for p in providers {
                    out.entry(p.clone()).or_default();
                }
            }
        }
    }
    out.into_iter()
        .map(|(n, rs)| (n, rs.into_iter().collect()))
        .collect()
}

/// Reverse neighbors: packages that depend on `name`.
fn reverse_neighbors(
    rev: &BTreeMap<String, BTreeSet<String>>,
    name: &str,
) -> Vec<(String, Vec<Relation>)> {
    rev.get(name)
        .map(|s| {
            s.iter()
                .map(|n| (n.clone(), Vec::new()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
}

/// `Provides:` map: virtual name → provider package names.
pub fn provides_map(db: &PkgDb) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, recs) in &db.by_name {
        for rec in recs {
            if let Some(v) = rec.get("Provides") {
                for e in parse_dep_field(Relation::Provides, v) {
                    for alt in e.alternatives {
                        map.entry(alt).or_default().push(name.clone());
                    }
                }
            }
        }
    }
    map
}

/// Walk the dependency graph from `roots`. BFS order; each node
/// appears once per unique (name, depth-first-path) — actually once
/// per name at its shallowest depth; repeats marked `repeated`.
pub fn walk(db: &PkgDb, roots: &[String], opts: &WalkOpts) -> Result<Vec<Node>, ArdError> {
    // validate roots
    for r in roots {
        if db.get(r).is_none() {
            return Err(ArdError::UnknownPackage(r.clone()));
        }
    }
    let rev = if opts.reverse {
        Some(build_reverse_index(db, &opts.relations))
    } else {
        None
    };
    let provides = provides_map(db);

    let mut nodes: Vec<Node> = Vec::new();
    let mut visited: BTreeMap<String, usize> = BTreeMap::new(); // name → first depth
    let mut queue: VecDeque<(String, usize, Vec<Relation>)> = VecDeque::new();

    for r in roots {
        queue.push_back((r.clone(), 0, Vec::new()));
    }

    while let Some((name, depth, via)) = queue.pop_front() {
        // BFS order guarantees the shallowest occurrence pops first;
        // each name expands exactly once, later hits are back-edges.
        let repeated = visited.contains_key(&name);
        visited.entry(name.clone()).or_insert(depth);
        let version = db
            .first(&name)
            .and_then(|p| p.version().map(|s| s.to_string()));
        nodes.push(Node {
            name: name.clone(),
            version,
            depth,
            via,
            repeated,
        });
        if repeated {
            continue;
        }
        if opts.max_depth > 0 && depth >= opts.max_depth {
            continue;
        }
        let neighbors: Vec<(String, Vec<Relation>)> = match &rev {
            Some(r) => reverse_neighbors(r, &name),
            None => forward_neighbors(db, &provides, &name, opts),
        };
        for (n, rels) in neighbors {
            queue.push_back((n, depth + 1, rels));
        }
        if nodes.len() > 100_000 {
            break;
        }
    }
    Ok(nodes)
}

/// Render nodes as indented `apt-rdepends`-style lines:
/// `pkg` or `pkg (= version)` with depth indentation.
pub fn render(nodes: &[Node]) -> String {
    let mut out = String::new();
    for n in nodes {
        for _ in 0..n.depth {
            out.push_str("  ");
        }
        match &n.version {
            Some(v) => out.push_str(&format!("{} (= {})\n", n.name, v)),
            None => out.push_str(&format!("{}\n", n.name)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const AVAIL: &str = "Package: libc6\nVersion: 2.36\nDepends: libgcc-s1\n\n\
Package: libgcc-s1\nVersion: 12.2\n\n\
Package: bash\nVersion: 5.2\nPre-Depends: libc6 (>= 2.34)\nDepends: libtinfo6 | libncurses6\n\n\
Package: libtinfo6\nVersion: 6.4\nDepends: libc6\n\n\
Package: libncurses6\nVersion: 6.4\nDepends: libc6\n\n\
Package: mail-transport-agent\nVersion: 1.0\nProvides: mail-transport-agent\n\n\
Package: postfix\nVersion: 3.7\nProvides: mail-transport-agent\nDepends: libc6\n\n\
Package: mutt\nVersion: 2.2\nDepends: libc6, postfix | exim4 | sendmail\nRecommends: bash\n";

    fn db() -> PkgDb {
        PkgDb::parse(AVAIL).unwrap()
    }

    #[test]
    fn parses_records() {
        let db = db();
        assert_eq!(db.by_name.len(), 8);
        assert_eq!(db.first("bash").unwrap().version(), Some("5.2"));
    }

    #[test]
    fn dep_field_alternatives() {
        let edges = parse_dep_field(
            Relation::Depends,
            "libtinfo6 | libncurses6, libc6 (>= 2.30) [amd64]",
        );
        assert_eq!(edges.len(), 2);
        assert_eq!(edges[0].alternatives, vec!["libtinfo6", "libncurses6"]);
        assert_eq!(edges[1].alternatives, vec!["libc6"]);
        assert_eq!(edges[1].constraint.as_deref(), Some(">= 2.30"));
        assert_eq!(edges[1].arches, vec!["amd64"]);
    }

    #[test]
    fn forward_walk() {
        let nodes = walk(&db(), &["bash".to_string()], &WalkOpts::default()).unwrap();
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names[0], "bash");
        assert!(names.contains(&"libc6"));
        assert!(names.contains(&"libtinfo6"));
        assert!(names.contains(&"libncurses6"));
        // libc6 reached via libncurses6/libtinfo6 at depth 2
        let libc6 = nodes.iter().find(|n| n.name == "libc6").unwrap();
        assert_eq!(libc6.depth, 2);
    }

    #[test]
    fn reverse_walk() {
        let opts = WalkOpts {
            reverse: true,
            ..Default::default()
        };
        let nodes = walk(&db(), &["libc6".to_string()], &opts).unwrap();
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"bash"));
        assert!(names.contains(&"mutt"));
        assert!(names.contains(&"libtinfo6"));
    }

    #[test]
    fn depth_limit() {
        let opts = WalkOpts {
            max_depth: 1,
            ..Default::default()
        };
        let nodes = walk(&db(), &["bash".to_string()], &opts).unwrap();
        assert!(nodes.iter().all(|n| n.depth <= 1));
    }

    #[test]
    fn unknown_root_errors() {
        assert_eq!(
            walk(&db(), &["nonexistent".to_string()], &WalkOpts::default()),
            Err(ArdError::UnknownPackage("nonexistent".into()))
        );
    }

    #[test]
    fn cycle_marked_repeated() {
        // libc6 -> libgcc-s1 has no cycle; make one: a->b->a via Provides? use real cycle:
        let avail = "Package: a\nVersion: 1\nDepends: b\n\nPackage: b\nVersion: 1\nDepends: a\n";
        let db = PkgDb::parse(avail).unwrap();
        let nodes = walk(&db, &["a".to_string()], &WalkOpts::default()).unwrap();
        let b_node = nodes.iter().find(|n| n.name == "b").unwrap();
        let a_again = nodes.iter().find(|n| n.name == "a" && n.depth > 0);
        assert!(a_again.is_some());
        assert!(nodes.iter().any(|n| n.repeated));
        let _ = b_node;
    }

    #[test]
    fn provides_virtual() {
        let map = provides_map(&db());
        assert!(map.contains_key("mail-transport-agent"));
    }

    #[test]
    fn relation_parse() {
        assert_eq!(Relation::parse("depends"), Some(Relation::Depends));
        assert_eq!(Relation::parse("Pre-Depends"), Some(Relation::PreDepends));
        assert_eq!(Relation::parse("bogus"), None);
    }

    #[test]
    fn render_indents() {
        let nodes = walk(&db(), &["bash".to_string()], &WalkOpts::default()).unwrap();
        let text = render(&nodes);
        assert!(text.contains("bash (= 5.2)"));
        assert!(text.contains("    libc6 (= 2.36)"));
    }
}
