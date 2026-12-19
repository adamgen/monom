//! Command packing: walks the words from the project root to the command
//! they name. The words after it are its arguments.

use crate::discover::stem_matches;
use crate::root::find_project_root;
use crate::util::{join, reason};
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
        return Err(Error::Other("no command tokens provided".into()));
    }
    let mut dir = find_project_root().map_err(Error::Other)?;
    for (i, w) in words.iter().enumerate() {
        let abs = join(&[&dir, w]);
        let meta = match fs::metadata(&abs) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let matches = stem_matches(&dir, w);
                return match matches.len() {
                    0 => Err(Error::Other(format!("command not found: {abs}"))),
                    1 => Ok((join(&[&dir, &matches[0]]), i + 1)),
                    _ => Err(Error::Other(format!(
                        "ambiguous command {}: matches {}",
                        words[..=i].join("/"),
                        matches.join(", ")
                    ))),
                };
            }
            Err(e) => {
                return Err(Error::Other(format!(
                    "cannot resolve {abs}: {}",
                    reason(&e)
                )))
            }
        };
        if meta.is_dir() {
            dir = abs;
            continue;
        }
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(Error::Other(format!("command is not executable: {abs}")));
        }
        return Ok((abs, i + 1));
    }
    Err(Error::Group(dir))
}
