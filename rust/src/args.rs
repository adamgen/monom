//! `mnmd args`: one flag's value from a command's arguments.

use crate::util::quote;

pub const USAGE: &str = "usage: mnmd args [--boolean] [--short <char>] <name> -- [args...]";

#[derive(Default)]
pub struct Spec {
    pub name: String,
    pub short: String,
    pub boolean: bool,
}

fn valid_name(n: &str) -> bool {
    let mut b = n.bytes();
    matches!(b.next(), Some(c) if c.is_ascii_alphanumeric())
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

pub fn parse_spec(argv: &[String]) -> Result<(Spec, &[String]), String> {
    let mut spec = Spec::default();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--boolean" => spec.boolean = true,
            "--short" => {
                if i + 1 >= argv.len() || argv[i + 1].chars().count() != 1 {
                    return Err("--short takes one character, as in: --short e".into());
                }
                i += 1;
                spec.short = argv[i].clone();
            }
            _ => break,
        }
        i += 1;
    }
    if i >= argv.len() || argv[i] == "--" {
        return Err(USAGE.into());
    }
    spec.name = argv[i].clone();
    if !valid_name(&spec.name) {
        return Err(format!(
            "invalid flag name {}: use letters, digits, - and _",
            quote(&spec.name)
        ));
    }
    if i + 1 >= argv.len() || argv[i + 1] != "--" {
        return Err(USAGE.into());
    }
    Ok((spec, &argv[i + 2..]))
}

pub fn lookup(spec: &Spec, args: &[String]) -> Result<(String, bool), String> {
    let long = format!("--{}", spec.name);
    let short = if spec.short.is_empty() {
        String::new()
    } else {
        format!("-{}", spec.short)
    };
    let no = format!("--no-{}", spec.name);
    let eq = format!("{long}=");
    let (mut value, mut found) = (String::new(), false);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            break;
        }
        if spec.boolean {
            if a == long || a == short {
                (value, found) = ("true".into(), true);
            } else if a == no {
                (value, found) = ("false".into(), true);
            }
        } else if let Some(v) = a.strip_prefix(&eq) {
            (value, found) = (v.into(), true);
        } else if a == long || (!short.is_empty() && a == short) {
            if i + 1 >= args.len() {
                return Err(format!("{a} needs a value: {a} <value>"));
            }
            i += 1;
            (value, found) = (args[i].clone(), true);
        }
        i += 1;
    }
    if spec.boolean && !found {
        value = "false".into();
    }
    Ok((value, found))
}
