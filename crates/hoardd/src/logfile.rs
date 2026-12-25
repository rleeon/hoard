//! `hoardd.log`, kept from growing for ever. It is one file and not a dated set
//! because `hoard sync logs`, the feedback report and the window all read it by
//! that name; without a limit it reached 96 MB in three months.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Two or three weeks of an ordinary machine.
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const KEPT_BYTES: u64 = MAX_BYTES / 2;

pub struct LogFile {
    path: PathBuf,
    file: File,
    len: u64,
    max: u64,
    kept: u64,
}

impl LogFile {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        Self::open_capped(path, MAX_BYTES, KEPT_BYTES)
    }

    fn open_capped(path: PathBuf, max: u64, kept: u64) -> io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let len = file.metadata()?.len();
        Ok(Self {
            path,
            file,
            len,
            max,
            kept,
        })
    }
}

impl Write for LogFile {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        if self.len > self.max {
            // Whatever happens, count again from here: a file that cannot be cut
            // must not be read back on every line.
            self.len = drop_oldest(&self.path, self.kept).unwrap_or(0);
        }
        let written = self.file.write(line)?;
        self.len += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Leaves the last `kept` bytes, from a whole line on, and says how many those are.
/// In place: a second `hoardd`, on its way out because this one is running, may
/// have the file open too.
fn drop_oldest(path: &Path, kept: u64) -> io::Result<u64> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(kept)))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    let line = tail.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
    file.set_len(0)?;
    file.rewind()?;
    file.write_all(&tail[line..])?;
    Ok((tail.len() - line) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_lines_go_when_it_is_full() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hoardd.log");
        std::fs::write(&path, "from the last run\n").unwrap();
        let mut log = LogFile::open_capped(path.clone(), 1000, 500).unwrap();
        for n in 0..200 {
            writeln!(log, "line {n}").unwrap();
            assert!(std::fs::metadata(&path).unwrap().len() <= 1000 + 10);
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let first = text.lines().next().unwrap();
        assert!(first.starts_with("line "), "cut mid-line: {first}");
        assert!(text.ends_with("line 198\nline 199\n"));
    }
}
