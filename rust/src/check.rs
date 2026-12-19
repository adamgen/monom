//! `mnmd check`: validates the config file, the registered command set and
//! the map file, and reports each problem with its severity.

use crate::config::{self, Kind, Settings, SEVERITY_ERROR, SEVERITY_WARNING};
use crate::discover::{discover, stem_matches};
use crate::filter::has_space_in_segment;
use crate::mapfile::{self, Node, FILE_NAME};
use crate::util::{hint, join, quote, reason, scan_lines, split};
use std::fs;
use std::os::unix::fs::PermissionsExt;

const PATH_SPACES: &str = "path-spaces";
const DECLARED: &str = "declared-commands";
const CONFIG: &str = "config";
const ROOT_CONTENTS: &str = "root-contents";
const COMMAND_NAMES: &str = "command-names";
const COMMAND_MAP: &str = "command-map";
/// Returned when default discovery has no project root to walk.
pub const NO_ROOT: &str = "no project root to discover commands in";
pub const USER_SEVERITY_ENV: &str = "MONOM_CHECK_ROOT_CONTENTS";

pub struct Problem {
    check: &'static str,
    pub severity: &'static str,
    message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: [{}] {}", self.severity, self.check, self.message)
    }
}

#[derive(Default)]
pub struct Report {
    pub commands: Vec<String>,
    pub discovered: bool,
    pub problems: Vec<Problem>,
}

impl Report {
    pub fn count(&self, severity: &str) -> usize {
        self.problems
            .iter()
            .filter(|p| p.severity == severity)
            .count()
    }

    fn error(&mut self, check: &'static str, message: String) {
        self.problems.push(Problem {
            check,
            severity: SEVERITY_ERROR,
            message,
        });
    }
}

pub fn check(root: &str, user_config: &str, user_severity: &str) -> Result<Report, String> {
    let mut rep = Report::default();
    if user_config.is_empty() {
        return Err("no monom config file path".into());
    }
    let cfg = config::load(user_config)?;
    let mut root_contents = Vec::new();

    let mut settings = Settings::default();
    if !user_severity.is_empty() {
        match config::parse_severity(user_severity) {
            Some(v) => settings.root_contents = v.into(),
            None => rep.error(
                CONFIG,
                format!(
                    "{USER_SEVERITY_ENV}={}: want {} or {}",
                    quote(user_severity),
                    quote(SEVERITY_WARNING),
                    quote(SEVERITY_ERROR)
                ),
            ),
        }
    }

    let mut complete_out = Vec::new();
    match cfg.kind {
        Kind::Declarative => {
            for p in &cfg.problems {
                rep.error(CONFIG, format!("{user_config}: {p}"));
            }
            settings = settings.merge(cfg.settings.clone());
        }
        Kind::Script => {
            match config::run_hook(user_config, "config") {
                Err(e) => rep.error(CONFIG, format!("config hook failed: {e}")),
                Ok(out) => {
                    let (_, hook_settings, problems) = config::parse(&out, false);
                    for p in problems {
                        rep.error(CONFIG, format!("config hook output {p}"));
                    }
                    settings = settings.merge(hook_settings);
                }
            }
            complete_out = config::run_hook(user_config, "complete")
                .map_err(|e| {
                    hint(
                        format!("the complete hook failed: {e}"),
                        format!(
                            "run {} to see the error; it must exit 0 and print one command path per line",
                            quote(&format!("{user_config} complete"))
                        ),
                    )
                })?;
        }
        Kind::InertScript => root_contents.push(format!(
            "{user_config} has a shebang but is not executable, so its hooks never run (chmod +x {user_config})"
        )),
        Kind::Absent => {}
    }

    rep.commands = scan_lines(&complete_out)
        .into_iter()
        .filter(|l| !l.is_empty())
        .collect();
    if rep.commands.is_empty() {
        if root.is_empty() {
            return Err(NO_ROOT.into());
        }
        let res = discover(root, &cfg.declared, &settings);
        rep.commands = res.paths();
        rep.discovered = true;
        for msg in res.invalid {
            rep.error(DECLARED, msg);
        }
        for msg in res.conflicts {
            rep.error(COMMAND_NAMES, msg);
        }
        for s in res.skipped {
            root_contents.push(format!(
                "executable not registered: {}: {}",
                s.path, s.reason
            ));
        }
        for d in res.unreadable {
            root_contents.push(format!(
                "directory could not be read, so its commands are not registered: {d} (check its permissions)"
            ));
        }
    }

    for c in rep.commands.clone() {
        if has_space_in_segment(&c) {
            rep.error(
                PATH_SPACES,
                format!(
                    "{} has a space in its path, so it cannot be typed as a command; rename it",
                    quote(&c)
                ),
            );
        }
    }

    if !root.is_empty() {
        for msg in check_map(root) {
            rep.error(COMMAND_MAP, msg);
        }
    }

    let severity = if settings.root_contents == SEVERITY_ERROR {
        SEVERITY_ERROR
    } else {
        SEVERITY_WARNING
    };
    for message in root_contents {
        rep.problems.push(Problem {
            check: ROOT_CONTENTS,
            severity,
            message,
        });
    }
    Ok(rep)
}

fn check_map(root_dir: &str) -> Vec<String> {
    let path = join(&[root_dir, FILE_NAME]);
    let f = match fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return vec![],
        Err(e) => return vec![format!("{FILE_NAME} cannot be read: {}", reason(&e))],
    };
    let m = match mapfile::parse(f) {
        Ok(m) => m,
        Err(e) => return vec![format!("{FILE_NAME}: {e}")],
    };
    let mut problems = Vec::new();
    mapfile::walk(&m, &mut |cmd_path, n| {
        let tree = fs::metadata(join(&[root_dir, cmd_path]));
        match n {
            Node::Command(run) => {
                match &tree {
                    Ok(_) => problems.push(format!(
                        "{FILE_NAME}: command {} shadows tree path {cmd_path}",
                        quote(cmd_path)
                    )),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        let (d, s) = split(cmd_path);
                        let m = stem_matches(&join(&[root_dir, d]), s);
                        if m.len() == 1 {
                            problems.push(format!(
                                "{FILE_NAME}: command {} shadows tree path {d}{}",
                                quote(cmd_path),
                                m[0]
                            ));
                        }
                    }
                    Err(_) => {}
                }
                problems.extend(check_target(root_dir, cmd_path, run));
            }
            Node::Category(_) => {
                if matches!(&tree, Ok(meta) if !meta.is_dir()) {
                    problems.push(format!(
                        "{FILE_NAME}: category {} shadows tree command {cmd_path}",
                        quote(cmd_path)
                    ));
                }
            }
        }
    });
    problems
}

fn check_target(root_dir: &str, cmd_path: &str, target: &str) -> Option<String> {
    let q = quote(cmd_path);
    match fs::metadata(join(&[root_dir, target])) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(format!(
            "{FILE_NAME}: target of {q} does not exist: {target}"
        )),
        Err(e) => Some(format!(
            "{FILE_NAME}: target of {q} cannot be checked ({}): {target}",
            reason(&e)
        )),
        Ok(m) if m.is_dir() => Some(format!(
            "{FILE_NAME}: target of {q} is a directory: {target}"
        )),
        Ok(m) if m.permissions().mode() & 0o111 == 0 => Some(format!(
            "{FILE_NAME}: target of {q} is not executable: {target} (chmod +x {target})"
        )),
        Ok(_) => None,
    }
}
