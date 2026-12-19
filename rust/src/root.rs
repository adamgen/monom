//! Finds the project root: $_MONOM_PROJECT_ROOT, else the nearest directory
//! with a `monom` file, else the nearest git repository.

use crate::util::{dir, eval_symlinks, hint, join, reason};
use std::fs;

pub const CONFIG_FILE_NAME: &str = "monom";

pub fn find_project_root() -> Result<String, String> {
    if let Ok(env_root) = std::env::var("_MONOM_PROJECT_ROOT") {
        if !env_root.is_empty() && fs::metadata(&env_root).map(|m| m.is_dir()).unwrap_or(false) {
            return eval_symlinks(&env_root).map_err(|e| reason(&e).to_string());
        }
    }
    let pwd = std::env::current_dir().map_err(|e| {
        hint(
            format!("cannot use the current directory: {}", reason(&e)),
            "cd into the project again",
        )
    })?;
    let pwd = eval_symlinks(&pwd.to_string_lossy()).map_err(|e| {
        hint(
            format!("cannot use the current directory: {}", reason(&e)),
            "cd into the project again",
        )
    })?;

    let mut git_root = None;
    let mut d = pwd.clone();
    loop {
        if has_config_file(&d) {
            return Ok(d);
        }
        if git_root.is_none() && fs::symlink_metadata(join(&[&d, ".git"])).is_ok() {
            git_root = Some(d.clone());
        }
        let parent = dir(&d);
        if parent == d {
            break;
        }
        d = parent;
    }
    git_root.ok_or_else(|| {
        hint(
            format!("not in a project: neither {pwd} nor any directory above it has a monom file or a .git"),
            "cd into a project, or make this directory one with: touch monom",
        )
    })
}

pub fn has_config_file(d: &str) -> bool {
    fs::metadata(join(&[d, CONFIG_FILE_NAME]))
        .map(|m| m.is_file())
        .unwrap_or(false)
}
