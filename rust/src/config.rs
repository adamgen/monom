//! The `monom` config file: absent, declarative (settings and declared
//! commands), or a script whose `config` and `complete` hooks are run.

use crate::util::{clean, hint, path_match, quote, reason, scan_lines};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Absent,
    Declarative,
    Script,
    InertScript,
}

pub const SEVERITY_WARNING: &str = "warning";
pub const SEVERITY_ERROR: &str = "error";
const KEY_ROOT_CONTENTS: &str = "check.root-contents";
const KEY_DISCOVER_HIDE: &str = "discover.hide";
const KEY_STRIP_SUFFIX: &str = "discover.strip-suffix";

#[derive(Clone, Default)]
pub struct Settings {
    pub root_contents: String,
    pub hide: Vec<String>,
    pub strip_suffix: Option<bool>,
}

impl Settings {
    pub fn strips_suffix(&self) -> bool {
        self.strip_suffix.unwrap_or(true)
    }

    pub fn merge(mut self, over: Settings) -> Settings {
        if !over.root_contents.is_empty() {
            self.root_contents = over.root_contents;
        }
        self.hide.extend(over.hide);
        if over.strip_suffix.is_some() {
            self.strip_suffix = over.strip_suffix;
        }
        self
    }

    fn set(&mut self, key: &str, value: &str) -> Option<String> {
        match key {
            KEY_ROOT_CONTENTS => match parse_severity(value) {
                Some(v) => self.root_contents = v.into(),
                None => {
                    return Some(format!(
                        "invalid value {} for {key}: want {} or {}",
                        quote(value),
                        quote(SEVERITY_WARNING),
                        quote(SEVERITY_ERROR)
                    ))
                }
            },
            KEY_DISCOVER_HIDE => match normalize_hide_pattern(value) {
                Ok(p) => self.hide.push(p),
                Err(problem) => {
                    return Some(format!(
                        "invalid value {} for {key}: {problem}",
                        quote(value)
                    ))
                }
            },
            KEY_STRIP_SUFFIX => match value {
                "true" => self.strip_suffix = Some(true),
                "false" => self.strip_suffix = Some(false),
                _ => {
                    return Some(format!(
                        "invalid value {} for {key}: want {} or {}",
                        quote(value),
                        quote("true"),
                        quote("false")
                    ))
                }
            },
            _ => {
                return Some(format!(
                    "unknown setting {} (the settings are {KEY_ROOT_CONTENTS}, {KEY_DISCOVER_HIDE} and {KEY_STRIP_SUFFIX})",
                    quote(key)
                ))
            }
        }
        None
    }
}

pub struct File {
    pub path: String,
    pub kind: Kind,
    pub declared: Vec<String>,
    pub settings: Settings,
    pub problems: Vec<String>,
}

pub fn load(path: &str) -> Result<File, String> {
    let mut f = File {
        path: path.into(),
        kind: Kind::Absent,
        declared: vec![],
        settings: Settings::default(),
        problems: vec![],
    };
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(f),
        Err(e) => return Err(cannot_read(path, &e)),
    };
    if !meta.is_file() {
        let kind = if meta.is_dir() {
            "a directory"
        } else {
            "not a regular file"
        };
        return Err(hint(
            format!("the monom config file {path} is {kind}"),
            "monom reads its config from a file named monom at the project root; rename what is there now",
        ));
    }
    let content = fs::read(path).map_err(|e| cannot_read(path, &e))?;
    if content.starts_with(b"#!") {
        f.kind = if meta.permissions().mode() & 0o111 != 0 {
            Kind::Script
        } else {
            Kind::InertScript
        };
        return Ok(f);
    }
    f.kind = Kind::Declarative;
    (f.declared, f.settings, f.problems) = parse(&content, true);
    Ok(f)
}

pub fn parse(content: &[u8], allow_declarations: bool) -> (Vec<String>, Settings, Vec<String>) {
    let (mut declared, mut settings, mut problems) = (vec![], Settings::default(), vec![]);
    for (i, raw) in scan_lines(content).iter().enumerate() {
        let n = i + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if let Some(p) = settings.set(key.trim(), value.trim()) {
                problems.push(format!("line {n}: {p}"));
            }
            continue;
        }
        if !allow_declarations {
            problems.push(format!(
                "line {n}: expected 'key = value', got {}",
                quote(line)
            ));
            continue;
        }
        match normalize_declaration(line) {
            Some(d) => declared.push(d),
            None => problems.push(format!(
                "line {n}: invalid declaration {}: must be a path inside the project root",
                quote(line)
            )),
        }
    }
    (declared, settings, problems)
}

pub fn parse_severity(v: &str) -> Option<&'static str> {
    match v {
        SEVERITY_WARNING => Some(SEVERITY_WARNING),
        SEVERITY_ERROR => Some(SEVERITY_ERROR),
        _ => None,
    }
}

fn trim_slashes(v: &str) -> &str {
    let p = v.strip_prefix("./").unwrap_or(v);
    p.strip_suffix('/').unwrap_or(p)
}

/// Whether a path has a `.` or `..` segment.
fn has_dot_segment(p: &str) -> bool {
    p.split('/').any(|s| s == "." || s == "..")
}

fn normalize_hide_pattern(v: &str) -> Result<String, &'static str> {
    let p = trim_slashes(v);
    if p.is_empty() {
        return Err("want a file name or a path pattern");
    }
    if p.starts_with('/') || has_dot_segment(p) {
        return Err("must be a name or a path inside the project root");
    }
    if path_match(p, "").is_err() {
        return Err("invalid pattern: a [ without its ], or a \\ at the end");
    }
    Ok(p.into())
}

fn normalize_declaration(line: &str) -> Option<String> {
    let p = trim_slashes(line);
    if p.is_empty() || p.starts_with('/') || has_dot_segment(p) {
        return None;
    }
    Some(clean(p))
}

pub fn has_shebang(p: &str) -> bool {
    use std::io::Read;
    let Ok(f) = fs::File::open(p) else {
        return false;
    };
    let mut buf = [0u8; 2];
    f.take(2).read_exact(&mut buf).is_ok() && &buf == b"#!"
}

fn cannot_read(path: &str, e: &std::io::Error) -> String {
    hint(
        format!("cannot read the monom config file {path}: {}", reason(e)),
        "check its permissions",
    )
}

/// Runs `<script> <hook>` and returns its stdout, or the failure: the
/// command line quoted, how it ended, and its stderr.
pub fn run_hook(script: &str, hook: &str) -> Result<Vec<u8>, String> {
    let cmdline = quote(&format!("{script} {hook}"));
    let out = Command::new(script)
        .arg(hook)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| {
            format!("{cmdline} could not be started; check that its #! line names an interpreter that is installed")
        })?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let mut r = format!(
        "{cmdline} exited with status {}",
        out.status.code().unwrap_or(-1)
    );
    let msg = String::from_utf8_lossy(&out.stderr);
    let msg = msg.trim();
    if !msg.is_empty() {
        r = format!("{r}: {msg}");
    }
    Err(r)
}

impl File {
    pub fn project_settings(&self) -> Settings {
        match self.kind {
            Kind::Declarative => self.settings.clone(),
            Kind::Script => match run_hook(&self.path, "config") {
                Ok(out) => parse(&out, false).1,
                Err(_) => Settings::default(),
            },
            _ => Settings::default(),
        }
    }
}
