//! Completion candidates: the next path segment of each command that the
//! completed words lead to and the partial word prefixes.

use std::collections::HashSet;

pub fn filter(commands: &[String], words: &[String]) -> Vec<String> {
    let (completed, partial): (&[String], &str) = match words.split_last() {
        Some((last, rest)) => (rest, last.as_str()),
        None => (&[], ""),
    };
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for cmd in commands {
        if has_space_in_segment(cmd) {
            continue;
        }
        let parts: Vec<&str> = cmd.split('/').collect();
        if parts.len() <= completed.len() {
            continue;
        }
        if completed.iter().zip(&parts).any(|(w, p)| w != p) {
            continue;
        }
        let token = parts[completed.len()];
        if token.starts_with(partial) && seen.insert(token) {
            result.push(token.to_string());
        }
    }
    result
}

pub fn has_space_in_segment(path: &str) -> bool {
    path.contains(' ')
}
