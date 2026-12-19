//! monom-map.json: a JSON tree of categories and commands, each command a
//! run target relative to the project root.

use crate::util::{clean, hint, join, quote, reason};
use std::collections::BTreeMap;

pub const FILE_NAME: &str = "monom-map.json";
const RESERVED: [&str; 4] = ["run", "complete", "pre-run", "post-run"];

pub enum Node {
    Command(String),
    Category(BTreeMap<String, Node>),
}

pub fn load(root_dir: &str) -> Result<Node, String> {
    let path = join(&[root_dir, FILE_NAME]);
    let f = std::fs::File::open(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            hint(
                format!("there is no {FILE_NAME} in the project root {root_dir}"),
                "create it, or stop calling mnmd map from the monom config file",
            )
        } else {
            hint(
                format!("cannot read {path}: {}", reason(&e)),
                "check its permissions",
            )
        }
    })?;
    parse(f).map_err(|e| format!("{path}: {e}"))
}

pub fn parse(mut r: impl std::io::Read) -> Result<Node, String> {
    let mut buf = Vec::new();
    if let Err(e) = r.read_to_end(&mut buf) {
        return Err(format!("cannot be read: {}", reason(&e)));
    }
    match parse_tokens(&buf) {
        Err(e) if e == INVALID_JSON => Err(syntax_at(&buf)),
        r => r,
    }
}

fn parse_tokens(buf: &[u8]) -> Result<Node, String> {
    let mut dec = Decoder::new(buf);
    match dec.token() {
        Ok(Tok::Delim(b'{')) => {}
        Ok(_) => return Err("top level must be a JSON object".into()),
        Err(e) => return Err(invalid_json(e)),
    }
    match parse_object(&mut dec, "")? {
        Node::Command(_) => Err(
            r#"top level must be a category, not a command (remove the top-level "run" key)"#
                .into(),
        ),
        root => Ok(root),
    }
}

fn parse_object(dec: &mut Decoder, path: &str) -> Result<Node, String> {
    let at = if path.is_empty() {
        "top level".to_string()
    } else {
        quote(path)
    };
    let mut seen = std::collections::HashSet::new();
    let mut run_target = String::new();
    let mut children = BTreeMap::new();

    while dec.more() {
        let key = match dec.token() {
            Ok(Tok::Str(k)) => k,
            Ok(_) => return Err(INVALID_JSON.into()),
            Err(e) => return Err(invalid_json(e)),
        };
        if !seen.insert(key.clone()) {
            return Err(format!("duplicate key {} at {at}", quote(&key)));
        }
        if key == "$note" {
            if !matches!(dec.token(), Ok(Tok::Str(_))) {
                return Err(format!("$note at {at} must be a string"));
            }
        } else if key.starts_with('$') {
            return Err(format!(
                "unknown metadata key {} at {at} (only $note is recognized)",
                quote(&key)
            ));
        } else if key == "run" {
            let Ok(Tok::Str(target)) = dec.token() else {
                return Err(format!("\"run\" at {at} must be a string target path"));
            };
            validate_target(&target).map_err(|e| format!("run target at {at}: {e}"))?;
            run_target = target;
        } else if RESERVED.contains(&key.as_str()) {
            return Err(format!(
                "key {} at {at} is reserved for future per-command hooks; rename it",
                quote(&key)
            ));
        } else {
            validate_name(&key)
                .map_err(|e| format!("invalid name {} at {at}: {e}", quote(&key)))?;
            let child_path = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}/{key}")
            };
            let child = parse_value(dec, &child_path)?;
            children.insert(key, child);
        }
    }
    if let Err(e) = dec.token() {
        return Err(invalid_json(e));
    }
    if !run_target.is_empty() && !children.is_empty() {
        return Err(format!(
            "{at} has both a \"run\" target and children — a node is a command or a category, not both"
        ));
    }
    if !run_target.is_empty() {
        return Ok(Node::Command(run_target));
    }
    Ok(Node::Category(children))
}

fn parse_value(dec: &mut Decoder, path: &str) -> Result<Node, String> {
    match dec.token() {
        Err(e) => Err(invalid_json(e)),
        Ok(Tok::Str(v)) => {
            validate_target(&v).map_err(|e| format!("run target at {}: {e}", quote(path)))?;
            Ok(Node::Command(v))
        }
        Ok(Tok::Delim(b'{')) => parse_object(dec, path),
        Ok(_) => Err(format!(
            "value at {} must be a string target or an object",
            quote(path)
        )),
    }
}

fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("name is empty");
    }
    if name.contains([' ', '\t', '\n']) {
        return Err("name contains whitespace");
    }
    if name.contains('/') {
        return Err("name contains a slash — nest categories instead");
    }
    Ok(())
}

fn validate_target(target: &str) -> Result<(), String> {
    if target.is_empty() {
        return Err("target is empty".into());
    }
    if target.contains([' ', '\t', '\n']) {
        return Err(format!("target {} contains whitespace", quote(target)));
    }
    if target.starts_with('/') {
        return Err(format!(
            "target {} is absolute — targets are relative to the project root",
            quote(target)
        ));
    }
    let c = clean(target);
    if c == ".." || c.starts_with("../") {
        return Err(format!("target {} escapes the project root", quote(target)));
    }
    Ok(())
}

pub fn complete(root: &Node) -> Vec<String> {
    let mut paths = Vec::new();
    walk(root, &mut |p, n| {
        if let Node::Command(_) = n {
            paths.push(p.to_string());
        }
    });
    paths.sort();
    paths
}

/// Calls f for every node under root, depth first, children in name order.
pub fn walk(root: &Node, f: &mut dyn FnMut(&str, &Node)) {
    fn rec(n: &Node, prefix: &str, f: &mut dyn FnMut(&str, &Node)) {
        if let Node::Category(children) = n {
            for (k, child) in children {
                let p = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}/{k}")
                };
                f(&p, child);
                rec(child, &p, f);
            }
        }
    }
    rec(root, "", f)
}

/// The target's path segments and then the words left over, space
/// separated; "" when the words name nothing; Err(path) for a category.
pub fn resolve(root: &Node, words: &[String]) -> Result<String, String> {
    let mut cur = root;
    for (i, w) in words.iter().enumerate() {
        match cur {
            Node::Command(run) => {
                let mut parts: Vec<&str> = run.split('/').collect();
                parts.extend(words[i..].iter().map(|s| s.as_str()));
                return Ok(parts.join(" "));
            }
            Node::Category(children) => match children.get(w) {
                Some(c) => cur = c,
                None => return Ok(String::new()),
            },
        }
    }
    match cur {
        Node::Command(run) => Ok(run.replace('/', " ")),
        Node::Category(_) => Err(words.join("/")),
    }
}

enum JsonError {
    Eof,
    Syntax,
}

const INVALID_JSON: &str = "invalid JSON";

/// A JSON error found while walking the tokens; parse replaces a syntax
/// error with one that says where.
fn invalid_json(e: JsonError) -> String {
    match e {
        JsonError::Eof => r#"invalid JSON: the file ends early (a } or " is missing)"#.into(),
        JsonError::Syntax => INVALID_JSON.into(),
    }
}

/// The first JSON syntax error in data, by line and column: the walk reads
/// left to right and stops at it, so it is the one the walk hit.
fn syntax_at(data: &[u8]) -> String {
    let off = match first_bad(data) {
        Err(off) if off >= 1 => off,
        _ => return INVALID_JSON.into(),
    };
    let at = &data[..off - 1];
    let line = at.iter().filter(|&&c| c == b'\n').count() + 1;
    let col = match at.iter().rposition(|&c| c == b'\n') {
        Some(p) => at.len() - p,
        None => at.len() + 1,
    };
    format!("invalid JSON at line {line}, column {col}")
}

/// Validates a whole JSON document. Err is the offset Go's json.SyntaxError
/// gives: the bytes up to and including the first bad one, or the length
/// when the data ends early.
fn first_bad(b: &[u8]) -> Result<(), usize> {
    let mut i = 0;
    json_value(b, &mut i)?;
    ws(b, &mut i);
    if i < b.len() {
        return Err(i + 1);
    }
    Ok(())
}

fn ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && matches!(b[*i], b' ' | b'\t' | b'\r' | b'\n') {
        *i += 1;
    }
}

/// The byte at i, or Err(len) at the end of the data.
fn at(b: &[u8], i: usize) -> Result<u8, usize> {
    b.get(i).copied().ok_or(b.len())
}

fn json_value(b: &[u8], i: &mut usize) -> Result<(), usize> {
    ws(b, i);
    match at(b, *i)? {
        b'{' => {
            *i += 1;
            ws(b, i);
            if at(b, *i)? == b'}' {
                *i += 1;
                return Ok(());
            }
            loop {
                ws(b, i);
                if at(b, *i)? != b'"' {
                    return Err(*i + 1);
                }
                json_string(b, i)?;
                ws(b, i);
                if at(b, *i)? != b':' {
                    return Err(*i + 1);
                }
                *i += 1;
                json_value(b, i)?;
                ws(b, i);
                match at(b, *i)? {
                    b',' => *i += 1,
                    b'}' => {
                        *i += 1;
                        return Ok(());
                    }
                    _ => return Err(*i + 1),
                }
            }
        }
        b'[' => {
            *i += 1;
            ws(b, i);
            if at(b, *i)? == b']' {
                *i += 1;
                return Ok(());
            }
            loop {
                json_value(b, i)?;
                ws(b, i);
                match at(b, *i)? {
                    b',' => *i += 1,
                    b']' => {
                        *i += 1;
                        return Ok(());
                    }
                    _ => return Err(*i + 1),
                }
            }
        }
        b'"' => json_string(b, i),
        b'-' | b'0'..=b'9' => json_number(b, i),
        b't' => json_literal(b, i, b"true"),
        b'f' => json_literal(b, i, b"false"),
        b'n' => json_literal(b, i, b"null"),
        _ => Err(*i + 1),
    }
}

fn json_string(b: &[u8], i: &mut usize) -> Result<(), usize> {
    *i += 1;
    loop {
        let c = at(b, *i)?;
        *i += 1;
        match c {
            b'"' => return Ok(()),
            b'\\' => match at(b, *i)? {
                b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => *i += 1,
                b'u' => {
                    *i += 1;
                    for _ in 0..4 {
                        if !at(b, *i)?.is_ascii_hexdigit() {
                            return Err(*i + 1);
                        }
                        *i += 1;
                    }
                }
                _ => return Err(*i + 1),
            },
            c if c < 0x20 => return Err(*i),
            _ => {}
        }
    }
}

fn json_digits(b: &[u8], i: &mut usize) -> Result<(), usize> {
    if !at(b, *i)?.is_ascii_digit() {
        return Err(*i + 1);
    }
    while b.get(*i).is_some_and(|c| c.is_ascii_digit()) {
        *i += 1;
    }
    Ok(())
}

fn json_number(b: &[u8], i: &mut usize) -> Result<(), usize> {
    if b[*i] == b'-' {
        *i += 1;
    }
    if at(b, *i)? == b'0' {
        *i += 1;
    } else {
        json_digits(b, i)?;
    }
    if b.get(*i) == Some(&b'.') {
        *i += 1;
        json_digits(b, i)?;
    }
    if matches!(b.get(*i), Some(b'e' | b'E')) {
        *i += 1;
        if matches!(b.get(*i), Some(b'+' | b'-')) {
            *i += 1;
        }
        json_digits(b, i)?;
    }
    Ok(())
}

fn json_literal(b: &[u8], i: &mut usize, word: &[u8]) -> Result<(), usize> {
    for &w in word {
        if at(b, *i)? != w {
            return Err(*i + 1);
        }
        *i += 1;
    }
    Ok(())
}

enum Tok {
    Delim(u8),
    Str(String),
    Other,
}

#[derive(Clone, Copy, PartialEq)]
enum St {
    TopValue,
    ArrayStart,
    ArrayValue,
    ArrayComma,
    ObjectStart,
    ObjectKey,
    ObjectColon,
    ObjectValue,
    ObjectComma,
}

/// A streaming JSON tokenizer with the states and errors of Go's
/// json.Decoder.Token: it reads only as far as the caller asks.
struct Decoder<'a> {
    b: &'a [u8],
    p: usize,
    state: St,
    stack: Vec<St>,
}

impl<'a> Decoder<'a> {
    fn new(b: &'a [u8]) -> Self {
        Decoder {
            b,
            p: 0,
            state: St::TopValue,
            stack: Vec::new(),
        }
    }

    fn peek(&mut self) -> Option<u8> {
        while self.p < self.b.len() && matches!(self.b[self.p], b' ' | b'\t' | b'\r' | b'\n') {
            self.p += 1;
        }
        self.b.get(self.p).copied()
    }

    fn more(&mut self) -> bool {
        matches!(self.peek(), Some(c) if c != b']' && c != b'}')
    }

    fn value_allowed(&self) -> bool {
        matches!(
            self.state,
            St::TopValue | St::ArrayStart | St::ArrayValue | St::ObjectValue
        )
    }

    fn value_end(&mut self) {
        match self.state {
            St::ArrayStart | St::ArrayValue => self.state = St::ArrayComma,
            St::ObjectValue => self.state = St::ObjectComma,
            _ => {}
        }
    }

    fn token(&mut self) -> Result<Tok, JsonError> {
        loop {
            let c = self.peek().ok_or(JsonError::Eof)?;
            match c {
                b'[' | b'{' => {
                    if !self.value_allowed() {
                        return Err(JsonError::Syntax);
                    }
                    self.p += 1;
                    self.stack.push(self.state);
                    self.state = if c == b'[' {
                        St::ArrayStart
                    } else {
                        St::ObjectStart
                    };
                    return Ok(Tok::Delim(c));
                }
                b']' | b'}' => {
                    let ok = if c == b']' {
                        matches!(self.state, St::ArrayStart | St::ArrayComma)
                    } else {
                        matches!(self.state, St::ObjectStart | St::ObjectComma)
                    };
                    if !ok {
                        return Err(JsonError::Syntax);
                    }
                    self.p += 1;
                    self.state = self.stack.pop().unwrap_or(St::TopValue);
                    self.value_end();
                    return Ok(Tok::Delim(c));
                }
                b':' => {
                    if self.state != St::ObjectColon {
                        return Err(JsonError::Syntax);
                    }
                    self.p += 1;
                    self.state = St::ObjectValue;
                }
                b',' => {
                    self.state = match self.state {
                        St::ArrayComma => St::ArrayValue,
                        St::ObjectComma => St::ObjectKey,
                        _ => return Err(JsonError::Syntax),
                    };
                    self.p += 1;
                }
                b'"' if matches!(self.state, St::ObjectStart | St::ObjectKey) => {
                    let s = self.string()?;
                    self.state = St::ObjectColon;
                    return Ok(Tok::Str(s));
                }
                _ => {
                    if !self.value_allowed() {
                        return Err(JsonError::Syntax);
                    }
                    let v = self.value(c)?;
                    self.value_end();
                    return Ok(v);
                }
            }
        }
    }

    fn next(&mut self) -> Result<u8, JsonError> {
        let c = *self.b.get(self.p).ok_or(JsonError::Eof)?;
        self.p += 1;
        Ok(c)
    }

    fn value(&mut self, c: u8) -> Result<Tok, JsonError> {
        match c {
            b'"' => Ok(Tok::Str(self.string()?)),
            b't' => self.literal(b"true"),
            b'f' => self.literal(b"false"),
            b'n' => self.literal(b"null"),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(JsonError::Syntax),
        }
    }

    fn literal(&mut self, word: &[u8]) -> Result<Tok, JsonError> {
        for &w in word {
            if self.next()? != w {
                return Err(JsonError::Syntax);
            }
        }
        Ok(Tok::Other)
    }

    fn digits(&mut self) -> Result<(), JsonError> {
        if !self.next()?.is_ascii_digit() {
            return Err(JsonError::Syntax);
        }
        while self.b.get(self.p).is_some_and(|c| c.is_ascii_digit()) {
            self.p += 1;
        }
        Ok(())
    }

    fn number(&mut self) -> Result<Tok, JsonError> {
        if self.b[self.p] == b'-' {
            self.p += 1;
        }
        if self.b.get(self.p) == Some(&b'0') {
            self.p += 1;
        } else {
            self.digits()?;
        }
        if self.b.get(self.p) == Some(&b'.') {
            self.p += 1;
            self.digits()?;
        }
        if matches!(self.b.get(self.p), Some(b'e' | b'E')) {
            self.p += 1;
            if matches!(self.b.get(self.p), Some(b'+' | b'-')) {
                self.p += 1;
            }
            self.digits()?;
        }
        Ok(Tok::Other)
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let mut v = 0;
        for _ in 0..4 {
            let d = (self.next()? as char)
                .to_digit(16)
                .ok_or(JsonError::Syntax)?;
            v = v * 16 + d;
        }
        Ok(v)
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.p += 1;
        let mut out = Vec::new();
        loop {
            match self.next()? {
                b'"' => return Ok(String::from_utf8_lossy(&out).into_owned()),
                b'\\' => {
                    let c = match self.next()? {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let mut r = self.hex4()?;
                            if (0xd800..0xdc00).contains(&r)
                                && self.b.get(self.p..self.p + 2) == Some(b"\\u")
                            {
                                let save = self.p;
                                self.p += 2;
                                let lo = self.hex4()?;
                                if (0xdc00..0xe000).contains(&lo) {
                                    r = 0x10000 + ((r - 0xd800) << 10) + (lo - 0xdc00);
                                } else {
                                    self.p = save;
                                }
                            }
                            char::from_u32(r).unwrap_or('\u{fffd}')
                        }
                        _ => return Err(JsonError::Syntax),
                    };
                    let mut b = [0u8; 4];
                    out.extend_from_slice(c.encode_utf8(&mut b).as_bytes());
                }
                c if c < 0x20 => return Err(JsonError::Syntax),
                c => out.push(c),
            }
        }
    }
}
