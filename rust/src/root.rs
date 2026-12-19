//! Finds the project root: $_MONOM_PROJECT_ROOT, else the nearest directory
//! with a `monom` file, else the nearest git repository.

use crate::util::{dir, eval_symlinks, join, reason};
use std::fs;

pub const CONFIG_FILE_NAME: &str = "monom";

pub fn find_project_root() -> Result<String, String> {
    if let Ok(env_root) = std::env::var("_MONOM_PROJECT_ROOT") {
        if !env_root.is_empty() && fs::metadata(&env_root).map(|m| m.is_dir()).unwrap_or(false) {
            return eval_symlinks(&env_root).map_err(|e| reason(&e).to_string());
        }
    }
    let pwd = std::env::current_dir()
        .map_err(|e| format!("cannot determine working directory: {}", reason(&e)))?;
    let pwd = eval_symlinks(&pwd.to_string_lossy())
        .map_err(|e| format!("cannot resolve working directory: {}", reason(&e)))?;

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
        format!("no monom project root found (no 'monom' file or git repository in {pwd} or any parent, and $_MONOM_PROJECT_ROOT is unset)")
    })
}

pub fn has_config_file(d: &str) -> bool {
    fs::metadata(join(&[d, CONFIG_FILE_NAME]))
        .map(|m| m.is_file())
        .unwrap_or(false)
}
