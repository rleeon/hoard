//! Steam's text KeyValues (`localconfig.vdf`, `config.vdf`), read into a tree
//! and written back the way Steam writes them.
//!
//! Only what Hoard edits changes: the rest of the file goes back out with the
//! same keys, values and order. Spacing is Steam's own (tabs), which is what
//! Steam itself leaves on its next save anyway.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Str(String),
    Map(Vec<(String, Node)>),
}

impl Node {
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Node::Str(_) => None,
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Node> {
        match self {
            Node::Map(entries) => entries
                .iter_mut()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Node::Str(_) => None,
        }
    }

    pub fn path(&self, keys: &[&str]) -> Option<&Node> {
        keys.iter().try_fold(self, |node, key| node.get(key))
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Node::Str(s) => Some(s),
            Node::Map(_) => None,
        }
    }

    /// The map under `keys`, made on the way when missing. `None` when a key on
    /// the way holds a string: that file is not what it should be, and it is
    /// left alone.
    pub fn map_at(&mut self, keys: &[&str]) -> Option<&mut Node> {
        let mut node = self;
        for key in keys {
            let Node::Map(entries) = node else {
                return None;
            };
            let at = match entries
                .iter()
                .position(|(k, _)| k.eq_ignore_ascii_case(key))
            {
                Some(i) => i,
                None => {
                    entries.push((key.to_string(), Node::Map(Vec::new())));
                    entries.len() - 1
                }
            };
            node = &mut entries[at].1;
        }
        matches!(node, Node::Map(_)).then_some(node)
    }

    /// Sets `key` to a string in this map, in place when it exists.
    pub fn set(&mut self, key: &str, value: &str) {
        if let Node::Map(entries) = self {
            match entries
                .iter_mut()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
            {
                Some((_, v)) => *v = Node::Str(value.to_string()),
                None => entries.push((key.to_string(), Node::Str(value.to_string()))),
            }
        }
    }

    pub fn remove(&mut self, key: &str) {
        if let Node::Map(entries) = self {
            entries.retain(|(k, _)| !k.eq_ignore_ascii_case(key));
        }
    }
}

// ---- reading

pub fn parse(text: &str) -> Option<Node> {
    let mut tokens = Tokens {
        chars: text.char_indices().peekable(),
        text,
    };
    let entries = read_entries(&mut tokens, 0)?;
    Some(Node::Map(entries))
}

struct Tokens<'a> {
    chars: std::iter::Peekable<std::str::CharIndices<'a>>,
    text: &'a str,
}

#[derive(Debug, PartialEq)]
enum Token {
    Open,
    Close,
    Word(String),
    Invalid,
}

impl Tokens<'_> {
    fn next(&mut self) -> Option<Token> {
        loop {
            let (i, c) = *self.chars.peek()?;
            if c.is_whitespace() || c == '\u{FEFF}' {
                self.chars.next();
                continue;
            }
            if self.text[i..].starts_with("//") {
                for (_, c) in self.chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
                continue;
            }
            self.chars.next();
            return Some(match c {
                '{' => Token::Open,
                '}' => Token::Close,
                '"' => {
                    let mut s = String::new();
                    let mut closed = false;
                    while let Some((_, c)) = self.chars.next() {
                        match c {
                            '"' => {
                                closed = true;
                                break;
                            }
                            '\\' => match self.chars.next().map(|(_, c)| c) {
                                Some('n') => s.push('\n'),
                                Some('r') => s.push('\r'),
                                Some('t') => s.push('\t'),
                                Some(other) => s.push(other),
                                None => break,
                            },
                            c => s.push(c),
                        }
                    }
                    if !closed {
                        return Some(Token::Invalid);
                    }
                    Token::Word(s)
                }
                c => {
                    let mut s = String::from(c);
                    while let Some(&(_, c)) = self.chars.peek() {
                        if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                            break;
                        }
                        s.push(c);
                        self.chars.next();
                    }
                    Token::Word(s)
                }
            });
        }
    }
}

fn read_entries(t: &mut Tokens, depth: usize) -> Option<Vec<(String, Node)>> {
    if depth > 64 {
        return None;
    }
    let mut out = Vec::new();
    loop {
        let key = match t.next() {
            None if depth == 0 => return Some(out),
            Some(Token::Close) if depth > 0 => return Some(out),
            Some(Token::Word(k)) => k,
            _ => return None,
        };
        let value = match t.next()? {
            Token::Open => Node::Map(read_entries(t, depth + 1)?),
            Token::Word(v) => Node::Str(v),
            Token::Close | Token::Invalid => return None,
        };
        out.push((key, value));
    }
}

// ---- writing

pub fn write(root: &Node) -> String {
    let mut out = String::new();
    if let Node::Map(entries) = root {
        write_entries(&mut out, entries, 0);
    }
    out
}

fn write_entries(out: &mut String, entries: &[(String, Node)], depth: usize) {
    for (key, value) in entries {
        indent(out, depth);
        quoted(out, key);
        match value {
            Node::Str(v) => {
                out.push_str("\t\t");
                quoted(out, v);
                out.push('\n');
            }
            Node::Map(inner) => {
                out.push('\n');
                indent(out, depth);
                out.push_str("{\n");
                write_entries(out, inner, depth + 1);
                indent(out, depth);
                out.push_str("}\n");
            }
        }
    }
}

fn indent(out: &mut String, depth: usize) {
    out.extend(std::iter::repeat_n('\t', depth));
}

fn quoted(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCALCONFIG: &str = r#""UserLocalConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"apps"
				{
					"698780"
					{
						"LastPlayed"		"1764800000"
						"LaunchOptions"		"PROTON_LOG=1 %command% -windowed \"a b\""
					}
				}
			}
		}
	}
	"friends" { "x" "C:\\Games" }
}
"#;

    #[test]
    fn reads_nested_values_and_escapes() {
        let root = parse(LOCALCONFIG).unwrap();
        let app = root
            .path(&[
                "UserLocalConfigStore",
                "Software",
                "Valve",
                "Steam",
                "apps",
                "698780",
            ])
            .unwrap();
        assert_eq!(
            app.get("launchoptions").and_then(Node::str),
            Some(r#"PROTON_LOG=1 %command% -windowed "a b""#)
        );
        let friends = root
            .path(&["UserLocalConfigStore", "friends", "x"])
            .unwrap();
        assert_eq!(friends.str(), Some(r"C:\Games"));
    }

    #[test]
    fn writes_back_what_it_read() {
        let root = parse(LOCALCONFIG).unwrap();
        let again = parse(&write(&root)).unwrap();
        assert_eq!(root, again);
    }

    #[test]
    fn handles_bom_carriage_returns_and_unterminated_quotes() {
        let with_bom = format!("\u{FEFF}{LOCALCONFIG}");
        assert_eq!(parse(&with_bom), parse(LOCALCONFIG));

        let with_cr = "\"Root\"\n{\n\t\"k\"\t\t\"a\\rb\\nc\"\n}\n";
        let parsed = parse(with_cr).unwrap();
        assert_eq!(
            parsed.path(&["Root", "k"]).and_then(Node::str),
            Some("a\rb\nc")
        );
        assert_eq!(parse(&write(&parsed)), Some(parsed));

        assert!(parse("\"Root\"\n{\n\t\"k\"\t\t\"unterminated\n").is_none());
    }

    #[test]
    fn edits_make_the_way_and_keep_the_rest() {
        let mut root = parse(LOCALCONFIG).unwrap();
        let apps = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];
        let mut keys = apps.to_vec();
        keys.push("42");
        root.map_at(&keys)
            .unwrap()
            .set("LaunchOptions", "%command%");
        let text = write(&root);
        let back = parse(&text).unwrap();
        let mut path = keys.clone();
        path.push("LaunchOptions");
        assert_eq!(back.path(&path).and_then(Node::str), Some("%command%"));
        let mut old = apps.to_vec();
        old.extend(["698780", "LastPlayed"]);
        assert_eq!(back.path(&old).and_then(Node::str), Some("1764800000"));
    }

    #[test]
    fn a_broken_file_reads_as_nothing() {
        assert!(parse("\"a\" { \"b\" \"c\" ").is_none());
        assert!(parse("\"a\" }").is_none());
    }
}
