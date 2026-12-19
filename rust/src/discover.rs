//! Default discovery: walks the project root for executables and gates them
//! by shebang or name pattern, then strips script suffixes.

use crate::config::{has_shebang, Settings};
use crate::root::{has_config_file, CONFIG_FILE_NAME};
use crate::util::{join, path_match, quote, split};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;

const NOISE_DIRS: [&str; 6] = [
    "node_modules",
    "vendor",
    "__pycache__",
    "venv",
    "target",
    "dist",
];

fn name_pattern(n: &str) -> bool {
    let mut b = n.bytes();
    matches!(b.next(), Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit())
        && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}

pub struct Command {
    pub path: String,
}

pub struct Skipped {
    pub path: String,
    pub reason: String,
}

#[derive(Default)]
pub struct Result {
    pub commands: Vec<Command>,
    pub skipped: Vec<Skipped>,
    pub unreadable: Vec<String>,
    pub invalid: Vec<String>,
    pub conflicts: Vec<String>,
}

impl Result {
    pub fn paths(&self) -> Vec<String> {
        self.commands.iter().map(|c| c.path.clone()).collect()
    }
}

/// Directory entries sorted by name, as Go's os.ReadDir returns them.
fn read_dir_sorted(dir: &str) -> std::io::Result<Vec<(String, fs::FileType)>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        let Ok(t) = e.file_type() else { continue };
        out.push((e.file_name().to_string_lossy().into_owned(), t));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

pub fn discover(project_root: &str, declared: &[String], settings: &Settings) -> Result {
    let mut res = Result::default();
    let mut seen = HashSet::new();
    for d in declared {
        if seen.contains(d) {
            continue;
        }
        if let Some(problem) = validate_declared(project_root, d) {
            res.invalid.push(problem);
            continue;
        }
        seen.insert(d.clone());
        res.commands.push(Command { path: d.clone() });
    }

    walk(project_root, "", &settings.hide, &seen, &mut res);

    if settings.strips_suffix() {
        let commands = std::mem::take(&mut res.commands);
        let (kept, mut conflicts) = strip_suffixes(project_root, commands);
        conflicts.sort();
        res.commands = kept;
        res.conflicts = conflicts;
    }
    res.commands.sort_by(|a, b| a.path.cmp(&b.path));
    res
}

fn walk(dir: &str, rel: &str, hide: &[String], seen: &HashSet<String>, res: &mut Result) {
    let entries = match read_dir_sorted(dir) {
        Ok(e) => e,
        Err(_) => {
            res.unreadable.push(if rel.is_empty() {
                ".".into()
            } else {
                rel.into()
            });
            return;
        }
    };
    for (name, ft) in entries {
        let p = format!("{dir}/{name}");
        let r = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if ft.is_dir() {
            if !(is_hidden_or_private(&r, &name, hide)
                || NOISE_DIRS.contains(&name.as_str())
                || has_config_file(&p))
            {
                walk(&p, &r, hide, seen, res);
            }
            continue;
        }
        if is_hidden_or_private(&r, &name, hide) || r == CONFIG_FILE_NAME || seen.contains(&r) {
            continue;
        }
        if !is_executable_file(&p) {
            continue;
        }
        if r.contains(' ') {
            res.skipped.push(Skipped {
                path: r,
                reason: "its path has a space, so it cannot be typed as a command; rename it"
                    .into(),
            });
        } else if has_shebang(&p) || name_pattern(&name) {
            res.commands.push(Command { path: r });
        } else {
            res.skipped.push(Skipped {
                path: r,
                reason: "it has no #! line, and its name is not a-z, 0-9, - and _ starting with a-z or 0-9; add a #! line, rename it, or declare it in the monom config file".into(),
            });
        }
    }
}

fn is_hidden_or_private(rel: &str, name: &str, hide: &[String]) -> bool {
    if name.starts_with('.') || name.starts_with('_') {
        return true;
    }
    hide.iter().any(|pattern| {
        let subject = if pattern.contains('/') { rel } else { name };
        path_match(pattern, subject).unwrap_or(false)
    })
}

pub fn is_executable_file(p: &str) -> bool {
    fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn validate_declared(project_root: &str, rel: &str) -> Option<String> {
    if rel.contains(' ') {
        return Some(format!("declared command {} has a space in its path, so it cannot be typed as a command; rename it", quote(rel)));
    }
    match fs::metadata(join(&[project_root, rel])) {
        Err(_) => Some(format!(
            "declared command {} does not exist (declarations are paths from the project root)",
            quote(rel)
        )),
        Ok(m) if m.is_dir() => Some(format!(
            "declared command {} is a directory; declare the commands inside it",
            quote(rel)
        )),
        Ok(m) if m.permissions().mode() & 0o111 == 0 => Some(format!(
            "declared command {} is not executable (chmod +x {rel})",
            quote(rel)
        )),
        Ok(_) => None,
    }
}

/// The name without its last suffix, or "" when it has none (a leading or
/// trailing dot is not a suffix).
pub fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => &name[..i],
        _ => "",
    }
}

fn is_script(p: &str) -> bool {
    is_executable_file(p) && has_shebang(p)
}

/// The scripts in dir whose stem is `stem`, by name.
pub fn stem_matches(dir: &str, s: &str) -> Vec<String> {
    read_dir_sorted(dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|(n, _)| stem(n) == s && is_script(&join(&[dir, n])))
        .map(|(n, _)| n)
        .collect()
}

struct DirIndex {
    entries: HashMap<String, fs::FileType>,
    stems: HashMap<String, Vec<String>>,
}

fn read_dir_index(dir: &str) -> DirIndex {
    let mut idx = DirIndex {
        entries: HashMap::new(),
        stems: HashMap::new(),
    };
    for (n, t) in read_dir_sorted(dir).unwrap_or_default() {
        let s = stem(&n);
        if !s.is_empty() && is_script(&join(&[dir, &n])) {
            idx.stems.entry(s.to_string()).or_default().push(n.clone());
        }
        idx.entries.insert(n, t);
    }
    idx
}

fn strip_suffixes(project_root: &str, commands: Vec<Command>) -> (Vec<Command>, Vec<String>) {
    let mut dirs: HashMap<String, DirIndex> = HashMap::new();
    let mut reported = HashSet::new();
    let (mut kept, mut conflicts) = (Vec::new(), Vec::new());
    for mut c in commands {
        let (d, name) = split(&c.path);
        let (d, name) = (d.to_string(), name.to_string());
        let s = stem(&name).to_string();
        if s.is_empty() {
            kept.push(c);
            continue;
        }
        let idx = dirs
            .entry(d.clone())
            .or_insert_with(|| read_dir_index(&join(&[project_root, &d])));
        let scripts = idx.stems.get(&s).cloned().unwrap_or_default();
        if !scripts.contains(&name) {
            kept.push(c);
        } else if scripts.len() > 1 {
            kept.push(c);
            if reported.insert(format!("{d}{s}")) {
                let paths: Vec<String> = scripts.iter().map(|f| format!("{d}{f}")).collect();
                conflicts.push(format!(
                    "{} share the command name {d}{s}, so each keeps its suffix; rename all but one",
                    paths.join(", ")
                ));
            }
        } else if let Some(t) = idx.entries.get(&s) {
            let kind = if t.is_dir() { "directory" } else { "file" };
            conflicts.push(format!(
                "{} is not registered: its command name {d}{s} is taken by the {kind} {d}{s}; rename one of them",
                c.path
            ));
        } else {
            c.path = format!("{d}{s}");
            kept.push(c);
        }
    }
    (kept, conflicts)
}
