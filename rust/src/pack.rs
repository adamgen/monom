//! Command packing: walks the words from the project root to the command
//! they name. The words after it are its arguments.

use crate::discover::stem_matches;
use crate::root::find_project_root;
use crate::util::{hint, join, quote, reason};
use std::fs;
use std::os::unix::fs::PermissionsExt;

pub enum Error {
    /// The words name a command group (exit 3, no message).
    Group(String),
    Other(String),
}

/// The command's absolute path and how many words named it.
pub fn pack(words: &[String]) -> Result<(String, usize), Error> {
    if words.is_empty() {
        return Err(Error::Other(hint(
            "no command given",
            "give the words you would type after monom, as in: mnmd pack db migrate",
        )));
    }
    let mut dir = find_project_root().map_err(Error::Other)?;
    for (i, w) in words.iter().enumerate() {
        let typed = quote(&words[..=i].join(" "));
        let abs = join(&[&dir, w]);
        let meta = match fs::metadata(&abs) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let matches = stem_matches(&dir, w);
                return match matches.len() {
                    0 => Err(Error::Other(not_found(&words[..=i], &abs))),
                    1 => Ok((join(&[&dir, &matches[0]]), i + 1)),
                    _ => {
                        let mut full: Vec<&str> = words[..i].iter().map(String::as_str).collect();
                        full.push(&matches[0]);
                        Err(Error::Other(hint(
                            format!("{typed} names more than one script: {}", matches.join(", ")),
                            format!(
                                "type the full name, as in: monom {}; or rename the scripts so each has its own name",
                                full.join(" ")
                            ),
                        )))
                    }
                };
            }
            Err(e) => {
                return Err(Error::Other(hint(
                    format!("cannot open {abs}: {}", reason(&e)),
                    "check the permissions of that path and of the directories above it",
                )))
            }
        };
        if meta.is_dir() {
            dir = abs;
            continue;
        }
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(Error::Other(hint(
                format!("{typed} is not executable: {abs}"),
                format!("make it executable with: chmod +x {abs}"),
            )));
        }
        return Ok((abs, i + 1));
    }
    Err(Error::Group(dir))
}

/// Typed words that name nothing, and where to look instead: the group they
/// were typed in.
fn not_found(typed: &[String], abs: &str) -> String {
    let group = typed[..typed.len() - 1].join(" ");
    let look = if group.is_empty() {
        r#"run "monom" or press Tab to see the commands"#.to_string()
    } else {
        format!(
            "run {} or press Tab to see the commands in {group}",
            quote(&format!("monom {group}"))
        )
    };
    hint(
        format!(
            "{} is not a command: there is no {abs}",
            quote(&typed.join(" "))
        ),
        look,
    )
}
