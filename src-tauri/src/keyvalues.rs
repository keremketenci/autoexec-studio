//! Parser for Valve's plain-text KeyValues format (VDF).
//!
//! [`parse`] (with backslash escapes) reads `libraryfolders.vdf`, `loginusers.vdf`,
//! `appmanifest_*.acf` and the `resource/csgo_*.txt` localization files.
//! [`parse_raw`] (no escapes) reads the CS2 settings files `*.vcfg` and `cs2_video.txt`.
//! Keys keep their original order and duplicates are kept, because Valve files sometimes
//! repeat keys.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Obj(Vec<(String, Value)>),
}

impl Value {
    /// First child with the given key, compared case-insensitively like the engine does.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(items) => items
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Value::Str(_) => None,
        }
    }

    /// Follows a path of keys, for example `["AppState", "buildid"]`.
    pub fn path(&self, keys: &[&str]) -> Option<&Value> {
        keys.iter().try_fold(self, |v, k| v.get(k))
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            Value::Obj(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Obj(items) => items,
            Value::Str(_) => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, PartialEq)]
enum Token {
    Str(String),
    Open,
    Close,
    /// Platform conditional such as `[$WIN32]`; ignored.
    Cond,
}

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: usize,
    escapes: bool,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str, escapes: bool) -> Self {
        let src = src.strip_prefix('\u{feff}').unwrap_or(src);
        Self {
            chars: src.chars().peekable(),
            line: 1,
            escapes,
        }
    }

    fn err(&self, message: impl Into<String>) -> ParseError {
        ParseError {
            line: self.line,
            message: message.into(),
        }
    }

    fn next_token(&mut self) -> Result<Option<Token>, ParseError> {
        loop {
            let Some(&c) = self.chars.peek() else {
                return Ok(None);
            };
            match c {
                '\n' => {
                    self.line += 1;
                    self.chars.next();
                }
                c if c.is_whitespace() => {
                    self.chars.next();
                }
                '/' => {
                    self.chars.next();
                    if self.chars.peek() == Some(&'/') {
                        while let Some(&c) = self.chars.peek() {
                            if c == '\n' {
                                break;
                            }
                            self.chars.next();
                        }
                    } else {
                        // A lone slash starts an unquoted token
                        let mut s = String::from("/");
                        self.read_unquoted(&mut s);
                        return Ok(Some(Token::Str(s)));
                    }
                }
                '{' => {
                    self.chars.next();
                    return Ok(Some(Token::Open));
                }
                '}' => {
                    self.chars.next();
                    return Ok(Some(Token::Close));
                }
                '[' => {
                    for c in self.chars.by_ref() {
                        if c == ']' {
                            break;
                        }
                    }
                    return Ok(Some(Token::Cond));
                }
                '"' => {
                    self.chars.next();
                    return self.read_quoted().map(|s| Some(Token::Str(s)));
                }
                _ => {
                    let mut s = String::new();
                    self.read_unquoted(&mut s);
                    return Ok(Some(Token::Str(s)));
                }
            }
        }
    }

    fn read_quoted(&mut self) -> Result<String, ParseError> {
        let mut s = String::new();
        loop {
            match self.chars.next() {
                None => return Err(self.err("unterminated string")),
                Some('"') => return Ok(s),
                Some('\\') if self.escapes => match self.chars.next() {
                    Some('n') => s.push('\n'),
                    Some('t') => s.push('\t'),
                    Some('\\') => s.push('\\'),
                    Some('"') => s.push('"'),
                    Some(other) => {
                        s.push('\\');
                        s.push(other);
                    }
                    None => return Err(self.err("unterminated string")),
                },
                Some('\n') => {
                    self.line += 1;
                    s.push('\n');
                }
                Some(c) => s.push(c),
            }
        }
    }

    fn read_unquoted(&mut self, s: &mut String) {
        while let Some(&c) = self.chars.peek() {
            if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                break;
            }
            s.push(c);
            self.chars.next();
        }
    }
}

/// Parses a whole document with backslash escapes (`\"`, `\\`, `\n`, `\t`).
/// The result is an object holding the top-level pairs.
pub fn parse(src: &str) -> Result<Value, ParseError> {
    let mut lexer = Lexer::new(src, true);
    let items = parse_object(&mut lexer, true)?;
    Ok(Value::Obj(items))
}

/// Parses a document where a backslash is an ordinary character. CS2 writes its settings
/// files (`*.vcfg`, `cs2_video.txt`) this way: the backslash key is stored as `"\"`.
pub fn parse_raw(src: &str) -> Result<Value, ParseError> {
    let mut lexer = Lexer::new(src, false);
    let items = parse_object(&mut lexer, true)?;
    Ok(Value::Obj(items))
}

fn parse_object(lexer: &mut Lexer, top_level: bool) -> Result<Vec<(String, Value)>, ParseError> {
    let mut items = Vec::new();
    loop {
        let key = match lexer.next_token()? {
            None if top_level => return Ok(items),
            None => return Err(lexer.err("missing closing brace")),
            Some(Token::Close) if !top_level => return Ok(items),
            Some(Token::Close) => return Err(lexer.err("unexpected closing brace")),
            Some(Token::Open) => return Err(lexer.err("expected a key, found an opening brace")),
            Some(Token::Cond) => continue,
            Some(Token::Str(k)) => k,
        };
        let value = loop {
            match lexer.next_token()? {
                Some(Token::Cond) => continue,
                Some(Token::Str(v)) => break Value::Str(v),
                Some(Token::Open) => break Value::Obj(parse_object(lexer, false)?),
                Some(Token::Close) | None => {
                    return Err(lexer.err(format!("key \"{key}\" has no value")));
                }
            }
        };
        items.push((key, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_objects_and_comments() {
        let src = r#"
            // comment
            "AppState"
            {
                "appid"     "730"
                "StateFlags" "4"
                "UserConfig" { "language" "english" }
            }
        "#;
        let v = parse(src).unwrap();
        assert_eq!(
            v.path(&["AppState", "appid"]).unwrap().as_str(),
            Some("730")
        );
        assert_eq!(
            v.path(&["appstate", "userconfig", "LANGUAGE"])
                .unwrap()
                .as_str(),
            Some("english")
        );
    }

    #[test]
    fn handles_escapes_conditionals_and_unquoted_tokens() {
        let src = "lang { Tokens { \"A\" \"say \\\"hi\\\"\\n\" [$WIN32] B c:\\\\x } }";
        let v = parse(src).unwrap();
        let tokens = v.path(&["lang", "Tokens"]).unwrap();
        assert_eq!(tokens.get("A").unwrap().as_str(), Some("say \"hi\"\n"));
        assert_eq!(tokens.get("B").unwrap().as_str(), Some("c:\\\\x"));
    }

    #[test]
    fn keeps_duplicate_keys_and_strips_bom() {
        let v = parse("\u{feff}\"a\" \"1\" \"a\" \"2\"").unwrap();
        assert_eq!(v.entries().len(), 2);
        assert_eq!(v.get("a").unwrap().as_str(), Some("1"));
    }

    #[test]
    fn raw_mode_keeps_backslashes() {
        let src = r#""config" { "bindings" { "\" "toggleconsole" "`" "nextcross" } }"#;
        let v = parse_raw(src).unwrap();
        let binds = v.path(&["config", "bindings"]).unwrap();
        assert_eq!(binds.get("\\").unwrap().as_str(), Some("toggleconsole"));
        assert_eq!(binds.get("`").unwrap().as_str(), Some("nextcross"));
        // With escapes the backslash key swallows its closing quote
        assert!(parse(src).map_or(true, |e| e != v));
    }

    #[test]
    fn reports_errors() {
        assert!(parse("\"a\" { \"b\" \"c\"").is_err());
        assert!(parse("\"a\" \"unterminated").is_err());
        assert!(parse("}").is_err());
    }
}
