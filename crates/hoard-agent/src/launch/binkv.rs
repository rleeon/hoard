//! Steam's binary KeyValues, as `shortcuts.vdf` keeps them, read and written
//! back byte for byte.
//!
//! Every value keeps its own type byte and raw payload, so the fields Hoard
//! does not know (icons, tags, the last time played) go back out unchanged.
//! `crate::shortcuts` has a reader of its own that only takes names and ids;
//! this one exists because writing needs the whole file.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Map(Vec<(Vec<u8>, Value)>),
    Str(Vec<u8>),
    /// Any fixed-size value: its type byte and its bytes.
    Raw(u8, Vec<u8>),
}

const MAP: u8 = 0x00;
const STR: u8 = 0x01;
const END: u8 = 0x08;
const END_ALT: u8 = 0x0B;

fn fixed_size(kind: u8) -> Option<usize> {
    match kind {
        0x02..=0x04 | 0x06 => Some(4),
        0x07 | 0x0A => Some(8),
        _ => None,
    }
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key.as_bytes()))
                .map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn entries_mut(&mut self) -> Option<&mut Vec<(Vec<u8>, Value)>> {
        match self {
            Value::Map(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn str(&self) -> Option<String> {
        match self {
            Value::Str(b) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        }
    }

    /// An `int32` value read the way Steam stores app ids: signed on disk,
    /// unsigned in every folder name.
    pub fn u32(&self) -> Option<u32> {
        match self {
            Value::Raw(0x02, b) if b.len() == 4 => {
                Some(u32::from_le_bytes(b[..4].try_into().ok()?))
            }
            _ => None,
        }
    }

    /// Sets a string field, in place when it exists (whatever the case of its
    /// key: Steam has written both `LaunchOptions` and `launchoptions`).
    pub fn set_str(&mut self, key: &str, value: &str) {
        if let Value::Map(entries) = self {
            match entries
                .iter_mut()
                .find(|(k, _)| k.eq_ignore_ascii_case(key.as_bytes()))
            {
                Some((_, v)) => *v = Value::Str(value.as_bytes().to_vec()),
                None => entries.push((
                    key.as_bytes().to_vec(),
                    Value::Str(value.as_bytes().to_vec()),
                )),
            }
        }
    }
}

pub fn parse(bytes: &[u8]) -> Option<Value> {
    let mut pos = 0;
    let root = read_map(bytes, &mut pos, 0)?;
    Some(Value::Map(root))
}

fn cstr(bytes: &[u8], pos: &mut usize) -> Option<Vec<u8>> {
    let len = bytes.get(*pos..)?.iter().position(|b| *b == 0)?;
    let out = bytes[*pos..*pos + len].to_vec();
    *pos += len + 1;
    Some(out)
}

fn read_map(bytes: &[u8], pos: &mut usize, depth: usize) -> Option<Vec<(Vec<u8>, Value)>> {
    if depth > 32 {
        return None;
    }
    let mut out = Vec::new();
    loop {
        let kind = *bytes.get(*pos)?;
        *pos += 1;
        if kind == END || kind == END_ALT {
            return Some(out);
        }
        let key = cstr(bytes, pos)?;
        let value = match kind {
            MAP => Value::Map(read_map(bytes, pos, depth + 1)?),
            STR => Value::Str(cstr(bytes, pos)?),
            k => {
                let n = fixed_size(k)?;
                let raw = bytes.get(*pos..*pos + n)?.to_vec();
                *pos += n;
                Value::Raw(k, raw)
            }
        };
        out.push((key, value));
    }
}

pub fn write(root: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    if let Value::Map(entries) = root {
        write_map(&mut out, entries);
    }
    out
}

fn write_map(out: &mut Vec<u8>, entries: &[(Vec<u8>, Value)]) {
    for (key, value) in entries {
        let kind = match value {
            Value::Map(_) => MAP,
            Value::Str(_) => STR,
            Value::Raw(k, _) => *k,
        };
        out.push(kind);
        out.extend_from_slice(key);
        out.push(0);
        match value {
            Value::Map(inner) => write_map(out, inner),
            Value::Str(s) => {
                out.extend_from_slice(s);
                out.push(0);
            }
            Value::Raw(_, raw) => out.extend_from_slice(raw),
        }
    }
    out.push(END);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A `shortcuts.vdf` with one entry per `(appid, name, exe, options)`, with
    /// the fields Hoard does not read in between.
    pub(crate) fn shortcuts_file(entries: &[(u32, &str, &str, &str)]) -> Vec<u8> {
        let mut out = vec![MAP];
        out.extend_from_slice(b"shortcuts\0");
        for (i, (id, name, exe, opts)) in entries.iter().enumerate() {
            out.push(MAP);
            out.extend_from_slice(format!("{i}\0").as_bytes());
            out.push(0x02);
            out.extend_from_slice(b"appid\0");
            out.extend_from_slice(&id.to_le_bytes());
            for (k, v) in [
                ("AppName", *name),
                ("Exe", *exe),
                ("StartDir", "\"/x\""),
                ("LaunchOptions", *opts),
            ] {
                out.push(STR);
                out.extend_from_slice(k.as_bytes());
                out.push(0);
                out.extend_from_slice(v.as_bytes());
                out.push(0);
            }
            out.push(0x02);
            out.extend_from_slice(b"LastPlayTime\0");
            out.extend_from_slice(&1_764_800_000u32.to_le_bytes());
            out.push(MAP);
            out.extend_from_slice(b"tags\0");
            out.push(END);
            out.push(END);
        }
        out.push(END);
        out.push(END);
        out
    }

    #[test]
    fn writes_back_the_same_bytes() {
        let file = shortcuts_file(&[(
            4_252_986_850,
            "Cyberpunk2077.exe",
            "\"/g/c.exe\"",
            "%command% -x",
        )]);
        let root = parse(&file).unwrap();
        assert_eq!(write(&root), file);
        let entry = root.get("shortcuts").unwrap().get("0").unwrap();
        assert_eq!(entry.get("appid").and_then(Value::u32), Some(4_252_986_850));
        assert_eq!(
            entry.get("launchoptions").and_then(Value::str).as_deref(),
            Some("%command% -x")
        );
    }

    #[test]
    fn an_edit_changes_only_that_field() {
        let file = shortcuts_file(&[(7, "A", "a.exe", "")]);
        let mut root = parse(&file).unwrap();
        let shortcuts = root.entries_mut().unwrap().iter_mut().next().unwrap();
        let entry = shortcuts
            .1
            .entries_mut()
            .unwrap()
            .iter_mut()
            .next()
            .unwrap();
        entry.1.set_str("LaunchOptions", "x %command%");
        let back = parse(&write(&root)).unwrap();
        let e = back.get("shortcuts").unwrap().get("0").unwrap();
        assert_eq!(
            e.get("LaunchOptions").and_then(Value::str).as_deref(),
            Some("x %command%")
        );
        assert_eq!(e.get("AppName").and_then(Value::str).as_deref(), Some("A"));
    }

    #[test]
    fn a_cut_file_reads_as_nothing() {
        let file = shortcuts_file(&[(7, "A", "a.exe", "")]);
        assert!(parse(&file[..file.len() - 3]).is_none());
    }
}
