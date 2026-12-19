//! `mnmd install`: appends one `source` line for the src/monom beside the
//! running binary to the user's rc file.

use crate::util::{dir, eval_symlinks, join, quote, reason};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};

pub fn run(executable: &str) -> Result<(), String> {
    let src_monom = resolve_src_monom(executable)
        .map_err(|e| format!("could not resolve src/monom path: {}", reason(&e)))?;
    let rc = rc_file_for_shell(&std::env::var("SHELL").unwrap_or_default())?;
    let installed = already_installed(&rc, &src_monom)
        .map_err(|e| format!("could not read {rc}: {}", reason(&e)))?;
    if installed {
        crate::say!("already installed");
        return Ok(());
    }
    append_source_line(&rc, &src_monom)
        .map_err(|e| format!("could not write to {rc}: {}", reason(&e)))?;
    crate::say!("added to {rc}");
    crate::say!("restart your shell or run: source {rc}");
    Ok(())
}

fn resolve_src_monom(executable: &str) -> std::io::Result<String> {
    let real = eval_symlinks(executable)?;
    let root = dir(&dir(&real));
    Ok(join(&[&homebrew_opt_path(&root), "src", "monom"]))
}

/// <prefix>/Cellar/<formula>/<version>/<rest> becomes <prefix>/opt/<formula>/<rest>
/// when that opt link resolves to the same keg; any other path is unchanged.
fn homebrew_opt_path(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    let mut i = parts.len() as isize - 3;
    while i >= 2 {
        let u = i as usize;
        if parts[u] == "Cellar" {
            let prefix = parts[..u].join("/");
            let formula = parts[u + 1];
            let keg = join(&[&prefix, "Cellar", formula, parts[u + 2]]);
            let opt = join(&[&prefix, "opt", formula]);
            return match eval_symlinks(&opt) {
                Ok(target) if target == keg => {
                    let mut elems = vec![opt.as_str()];
                    elems.extend(&parts[u + 3..]);
                    join(&elems)
                }
                _ => path.into(),
            };
        }
        i -= 1;
    }
    path.into()
}

fn rc_file_for_shell(shell: &str) -> Result<String, String> {
    let home = std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .ok_or("could not determine home directory: $HOME is not set")?;
    if shell.ends_with("/zsh") {
        Ok(join(&[&home, ".zshrc"]))
    } else if shell.ends_with("/bash") {
        let profile = join(&[&home, ".bash_profile"]);
        if fs::metadata(&profile).is_ok() {
            Ok(profile)
        } else {
            Ok(join(&[&home, ".bashrc"]))
        }
    } else {
        Err(format!(
            "unsupported shell: {} (only zsh and bash are supported)",
            quote(shell)
        ))
    }
}

fn already_installed(rc: &str, src_monom: &str) -> std::io::Result<bool> {
    let data = match fs::read(rc) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let data = String::from_utf8_lossy(&data);
    Ok(data
        .split('\n')
        .any(|l| !l.trim().starts_with('#') && l.contains(src_monom)))
}

fn append_source_line(rc: &str, src_monom: &str) -> std::io::Result<()> {
    let mut f = fs::OpenOptions::new().append(true).create(true).open(rc)?;
    let line = format!("source \"{src_monom}\"");
    if needs_leading_newline(rc) {
        write!(f, "\n{line}\n")
    } else {
        writeln!(f, "{line}")
    }
}

fn needs_leading_newline(rc: &str) -> bool {
    let Ok(mut f) = fs::File::open(rc) else {
        return false;
    };
    let mut b = [0u8; 1];
    f.seek(SeekFrom::End(-1)).is_ok() && f.read_exact(&mut b).is_ok() && b[0] != b'\n'
}
