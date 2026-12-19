//! mnmd, the monom binary: a Rust port of cmd/mnmd, held to the same
//! declarative e2e cases (tests/cases) through MONOM_TREE.

mod args;
mod check;
mod config;
mod debuglog;
mod discover;
mod filter;
mod install;
mod mapfile;
mod pack;
mod root;
mod util;

use std::io::{BufRead, Write};
use std::process::exit;

const VERSION: &str = match option_env!("MONOM_VERSION") {
    Some(v) => v,
    None => "dev",
};

/// println! that ignores a closed stdout, as Go's fmt.Println does.
macro_rules! say {
    ($($t:tt)*) => {{
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}
pub(crate) use say;

/// eprintln! that ignores a closed stderr.
macro_rules! esay {
    ($($t:tt)*) => {{
        let _ = writeln!(std::io::stderr(), $($t)*);
    }};
}

const EXIT_ERROR: i32 = 1;
const EXIT_GROUP: i32 = 3;

/// A failed subcommand: its exit code, and the message printed after
/// "mnmd <subcommand>: " (none for the group signal).
struct Fail(i32, Option<String>);

impl From<String> for Fail {
    fn from(msg: String) -> Self {
        Fail(EXIT_ERROR, Some(msg))
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let sub = argv.get(1).map(String::as_str).unwrap_or("");

    if !matches!(sub, "install" | "version" | "--version")
        && std::env::var_os("MONOM_ACTIVE").is_none_or(|v| v.is_empty())
    {
        esay!("hint: run 'mnmd install' to activate shell integration");
    }
    if sub.is_empty() {
        usage();
        exit(EXIT_ERROR);
    }
    debuglog::log(|| format!("[mnmd] dispatch: args=({})", argv[1..].join(" ")));

    let rest = &argv[2..];
    let result = match sub {
        "filter" => run_filter(rest),
        "root" => run_root(),
        "pack" => run_pack(rest),
        "discover" => run_discover(),
        "check" => run_check(),
        "install" => run_install(),
        "map" => run_map(rest),
        "args" => run_args(rest),
        "version" | "--version" => {
            say!("{VERSION}");
            Ok(())
        }
        _ => {
            debuglog::log(|| format!("[mnmd] unknown subcommand: {}", util::quote(sub)));
            esay!("mnmd: unknown subcommand {}", util::quote(sub));
            usage();
            exit(EXIT_ERROR);
        }
    };
    let _ = std::io::stdout().flush();
    if let Err(Fail(code, msg)) = result {
        if let Some(msg) = msg {
            let prefix = match sub {
                "pack" | "root" => "monom".to_string(),
                _ => format!("mnmd {sub}"),
            };
            esay!("{prefix}: {msg}");
        }
        exit(code);
    }
}

fn usage() {
    esay!("usage: mnmd <subcommand> [args...]");
    esay!("subcommands: filter, root, pack, discover, check, install, map, args, version");
}

/// `--split <text> [words...]`: the text split on whitespace, then the words.
fn split_words(argv: &[String]) -> Vec<String> {
    if argv.len() >= 2 && argv[0] == "--split" {
        let mut w: Vec<String> = argv[1].split_whitespace().map(String::from).collect();
        w.extend_from_slice(&argv[2..]);
        return w;
    }
    argv.to_vec()
}

fn print_lines(lines: &[String]) {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for l in lines {
        let _ = writeln!(out, "{l}");
    }
}

fn run_filter(rest: &[String]) -> Result<(), Fail> {
    let words = split_words(rest);
    let commands: Vec<String> = std::io::stdin()
        .lock()
        .split(b'\n')
        .map_while(Result::ok)
        .map(|l| String::from_utf8_lossy(l.strip_suffix(b"\r").unwrap_or(&l)).into_owned())
        .filter(|l| !l.is_empty())
        .collect();
    debuglog::log(|| {
        format!(
            "[mnmd filter] words=({}) commands={}",
            words.join(" "),
            commands.len()
        )
    });
    let results = filter::filter(&commands, &words);
    print_lines(&results);
    debuglog::log(|| {
        format!(
            "[mnmd filter] returning {} token(s): ({})",
            results.len(),
            results.join(" ")
        )
    });
    Ok(())
}

fn run_root() -> Result<(), Fail> {
    match root::find_project_root() {
        Ok(r) => {
            debuglog::log(|| format!("[mnmd root] found: {r}"));
            say!("{r}");
            Ok(())
        }
        Err(e) => {
            debuglog::log(|| format!("[mnmd root] failed: {}", util::first_line(e.as_str())));
            Err(e.into())
        }
    }
}

fn run_pack(rest: &[String]) -> Result<(), Fail> {
    let split = rest.first().is_some_and(|a| a == "--split");
    let words = split_words(rest);
    debuglog::log(|| format!("[mnmd pack] words=({})", words.join(" ")));
    match pack::pack(&words) {
        Ok((abs, used)) => {
            debuglog::log(|| {
                format!(
                    "[mnmd pack] resolved: {abs} ({used} of {} words)",
                    words.len()
                )
            });
            let mut out = vec![abs];
            if used < words.len() {
                if split {
                    out.extend_from_slice(&words[used..]);
                } else {
                    out.push(used.to_string());
                }
            }
            print_lines(&out);
            Ok(())
        }
        Err(pack::Error::Group(dir)) => {
            debuglog::log(|| format!("[mnmd pack] command group: {dir}"));
            Err(Fail(EXIT_GROUP, None))
        }
        Err(pack::Error::Other(e)) => {
            debuglog::log(|| format!("[mnmd pack] failed: {}", util::first_line(e.as_str())));
            Err(e.into())
        }
    }
}

fn run_discover() -> Result<(), Fail> {
    let project_root = root::find_project_root().inspect_err(|e| {
        debuglog::log(|| format!("[mnmd discover] no root: {}", util::first_line(e.as_str())));
    })?;
    let cfg =
        config::load(&util::join(&[&project_root, root::CONFIG_FILE_NAME])).inspect_err(|e| {
            debuglog::log(|| format!("[mnmd discover] config: {}", util::first_line(e.as_str())));
        })?;
    let settings = cfg.project_settings();
    let res = discover::discover(&project_root, &cfg.declared, &settings);
    debuglog::log(|| {
        format!(
            "[mnmd discover] root={project_root} registered={} skipped={}",
            res.commands.len(),
            res.skipped.len()
        )
    });
    print_lines(&res.paths());
    Ok(())
}

fn run_check() -> Result<(), Fail> {
    let root_result = root::find_project_root();
    let project_root = root_result.clone().unwrap_or_default();
    let mut user_config = std::env::var("_MONOM_USER_CONFIG").unwrap_or_default();
    if user_config.is_empty() {
        if let Err(e) = root_result {
            debuglog::log(|| format!("[mnmd check] no root: {}", util::first_line(e.as_str())));
            return Err(e.into());
        }
        user_config = util::join(&[&project_root, root::CONFIG_FILE_NAME]);
    }
    debuglog::log(|| format!("[mnmd check] root={project_root} config={user_config}"));
    let user_severity = std::env::var(check::USER_SEVERITY_ENV).unwrap_or_default();
    let report = check::check(&project_root, &user_config, &user_severity)
        .map_err(|e| match (e.as_str(), &root_result) {
            (check::NO_ROOT, Err(root_err)) => root_err.clone(),
            _ => e,
        })
        .inspect_err(|e| {
            debuglog::log(|| format!("[mnmd check] failed: {}", util::first_line(e.as_str())));
        })?;
    let lines: Vec<String> = report.problems.iter().map(|p| p.to_string()).collect();
    print_lines(&lines);
    let errs = report.count(config::SEVERITY_ERROR);
    let warns = report.count(config::SEVERITY_WARNING);
    debuglog::log(|| {
        format!(
            "[mnmd check] commands={} errors={errs} warnings={warns}",
            report.commands.len()
        )
    });
    if errs > 0 {
        return Err(format!(
            "{}, {} (listed above)",
            count(errs, "error"),
            count(warns, "warning")
        )
        .into());
    }
    let mut summary = format!("✔ {} OK", count(report.commands.len(), "command"));
    if report.discovered {
        summary += " (default discovery)";
    }
    if warns > 0 {
        summary += &format!(", {}", count(warns, "warning"));
    }
    say!("{summary}");
    Ok(())
}

fn run_map(rest: &[String]) -> Result<(), Fail> {
    let Some(action) = rest.first() else {
        return Err("usage: mnmd map <complete|resolve> [words...]"
            .to_string()
            .into());
    };
    let project_root = root::find_project_root().inspect_err(|e| {
        debuglog::log(|| {
            format!(
                "[mnmd map] no project root: {}",
                util::first_line(e.as_str())
            )
        });
    })?;
    let m = mapfile::load(&project_root).inspect_err(|e| {
        debuglog::log(|| format!("[mnmd map] load failed: {}", util::first_line(e.as_str())));
    })?;
    match action.as_str() {
        "complete" => {
            let paths = mapfile::complete(&m);
            debuglog::log(|| format!("[mnmd map complete] {} command(s)", paths.len()));
            print_lines(&paths);
            Ok(())
        }
        "resolve" => {
            let words = &rest[1..];
            match mapfile::resolve(&m, words) {
                Ok(out) => {
                    debuglog::log(|| {
                        format!(
                            "[mnmd map resolve] words=({}) -> {}",
                            words.join(" "),
                            util::quote(&out)
                        )
                    });
                    if !out.is_empty() {
                        say!("{out}");
                    }
                    Ok(())
                }
                Err(path) => {
                    debuglog::log(|| {
                        format!(
                            "[mnmd map resolve] words=({}): resolved path is a command group: {path}",
                            words.join(" ")
                        )
                    });
                    Err(Fail(EXIT_GROUP, None))
                }
            }
        }
        other => Err(format!(
            "unknown map subcommand {} (expected complete or resolve)",
            util::quote(other)
        )
        .into()),
    }
}

fn run_args(rest: &[String]) -> Result<(), Fail> {
    let (spec, args) = args::parse_spec(rest)?;
    let (value, found) = args::lookup(&spec, args)?;
    if found || spec.boolean {
        say!("{value}");
    }
    Ok(())
}

fn run_install() -> Result<(), Fail> {
    let exe = std::env::current_exe().map_err(|_| {
        util::hint(
            "cannot find the path of the running mnmd binary",
            "run mnmd by its full path, from a monom release or checkout",
        )
    })?;
    install::run(&exe.to_string_lossy())?;
    Ok(())
}

/// "1 error" or "2 errors".
fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}
