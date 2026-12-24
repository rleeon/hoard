//! The two zlib calls this crate needs, over libz-sys.

use std::alloc::{alloc, dealloc, Layout};
use std::os::raw::{c_int, c_uint, c_void};

use anyhow::{bail, Result};
use libz_sys as z;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    /// Bare deflate, as in a zip entry.
    Raw,
    Zlib,
    Gzip,
}

impl Wrap {
    fn window_bits(self) -> c_int {
        match self {
            Wrap::Raw => -15,
            Wrap::Zlib => 15,
            Wrap::Gzip => 15 + 16,
        }
    }
}

const ALIGN: usize = 16;

// libz-sys types the allocator as a non-null fn, so zlib's default can't be
// asked for: each block carries its size in front for the free.
unsafe extern "C" fn zalloc(_: *mut c_void, items: c_uint, size: c_uint) -> *mut c_void {
    let Some(n) = (items as usize)
        .checked_mul(size as usize)
        .and_then(|n| n.checked_add(ALIGN))
    else {
        return std::ptr::null_mut();
    };
    let Ok(layout) = Layout::from_size_align(n, ALIGN) else {
        return std::ptr::null_mut();
    };
    let p = alloc(layout);
    if p.is_null() {
        return std::ptr::null_mut();
    }
    p.cast::<usize>().write(n);
    p.add(ALIGN).cast()
}

unsafe extern "C" fn zfree(_: *mut c_void, ptr: *mut c_void) {
    if ptr.is_null() {
        return;
    }
    let p = ptr.cast::<u8>().sub(ALIGN);
    let n = p.cast::<usize>().read();
    dealloc(p, Layout::from_size_align_unchecked(n, ALIGN));
}

/// Boxed because zlib keeps a pointer back to it and refuses one that moved.
fn stream() -> Box<z::z_stream> {
    Box::new(z::z_stream {
        next_in: std::ptr::null_mut(),
        avail_in: 0,
        total_in: 0,
        next_out: std::ptr::null_mut(),
        avail_out: 0,
        total_out: 0,
        msg: std::ptr::null_mut(),
        state: std::ptr::null_mut(),
        zalloc,
        zfree,
        opaque: std::ptr::null_mut(),
        data_type: 0,
        adler: 0,
        reserved: 0,
    })
}

const STREAM_SIZE: c_int = std::mem::size_of::<z::z_stream>() as c_int;

struct Inflater(Box<z::z_stream>);

impl Drop for Inflater {
    fn drop(&mut self) {
        // SAFETY: initialised by `inflateInit2_` in `inflate`.
        unsafe { z::inflateEnd(&mut *self.0) };
    }
}

/// Inflate the stream `data` starts with: its bytes and how much of `data` it
/// took. `None` if it isn't one, or if it inflates past `budget`.
pub fn inflate(data: &[u8], wrap: Wrap, budget: usize) -> Option<(Vec<u8>, usize)> {
    let mut out = Vec::new();
    match inflate_into(data, wrap, budget, false, |p| out.extend_from_slice(p))? {
        (used, true) => Some((out, used)),
        _ => None,
    }
}

/// The first `n` inflated bytes of the stream `data` starts with, how much of
/// `data` they took, and whether the stream ended within them.
pub fn inflate_head(data: &[u8], wrap: Wrap, n: usize) -> Option<(Vec<u8>, usize, bool)> {
    let mut out = Vec::new();
    let (used, ended) = inflate_into(data, wrap, n, true, |p| out.extend_from_slice(p))?;
    Some((out, used, ended))
}

/// Inflate the stream `data` starts with into `sink`, at most `cap` bytes:
/// how much of `data` it took and whether it ended. Past `cap` it stops there
/// with `stop_at_cap`, else gives `None`, as it does for what isn't a stream.
/// What reached `sink` before a `None` stays there.
pub fn inflate_into(
    data: &[u8],
    wrap: Wrap,
    cap: usize,
    stop_at_cap: bool,
    mut sink: impl FnMut(&[u8]),
) -> Option<(usize, bool)> {
    let mut s = stream();
    // SAFETY: a fresh stream, and the version and size of the struct passed.
    let rc =
        unsafe { z::inflateInit2_(&mut *s, wrap.window_bits(), z::zlibVersion(), STREAM_SIZE) };
    if rc != z::Z_OK {
        return None;
    }
    let mut inf = Inflater(s);
    let s = &mut *inf.0;
    // zlib never writes through `next_in`.
    s.next_in = data.as_ptr().cast_mut();
    s.avail_in = c_uint::try_from(data.len()).ok()?;
    let mut produced = 0usize;
    let mut chunk = vec![0u8; 1 << 16];
    loop {
        s.next_out = chunk.as_mut_ptr();
        s.avail_out = chunk.len() as c_uint;
        // SAFETY: both buffers outlive the call and their lengths are set above.
        let rc = unsafe { z::inflate(s, z::Z_NO_FLUSH) };
        let n = chunk.len() - s.avail_out as usize;
        if produced + n > cap {
            if !stop_at_cap {
                return None;
            }
            sink(&chunk[..cap - produced]);
            return Some((s.total_in as usize, false));
        }
        sink(&chunk[..n]);
        produced += n;
        match rc {
            z::Z_STREAM_END => return Some((s.total_in as usize, true)),
            z::Z_OK => {}
            // A truncated stream ends here as Z_BUF_ERROR.
            _ => return None,
        }
    }
}

/// Deflate `raw` at these settings, handing each piece of output to `sink`;
/// `false` from it stops early and returns `Ok(false)`. Fed a megabyte at a
/// time, the same way whether checking or deflating back: zlib's output
/// doesn't depend on it, and one path for both means it can't drift.
pub fn deflate(
    raw: &[u8],
    level: u8,
    mem: u8,
    wrap: Wrap,
    mut sink: impl FnMut(&[u8]) -> bool,
) -> Result<bool> {
    let Some(mut d) = Deflater::new(level, mem, wrap) else {
        bail!("bad deflate settings {level}/{mem}");
    };
    for piece in raw.chunks(1 << 20) {
        if !d.push(piece, false, &mut sink)? {
            return Ok(false);
        }
    }
    d.push(&[], true, &mut sink)
}

/// Whether `head`, the start of what `comp` inflates to, deflates at these
/// settings to the start of `comp`. Uses a tight 512-byte initial slice so
/// wrong settings reject on the very first deflate block.
/// `whole` when `head` is all of it.
pub fn starts_like(head: &[u8], whole: bool, comp: &[u8], level: u8, mem: u8, wrap: Wrap) -> bool {
    let Some(mut d) = Deflater::new(level, mem, wrap) else {
        return false;
    };
    let mut at = 0usize;
    for (idx, piece) in head.chunks(1 << 16).enumerate() {
        let mut same = |out: &[u8]| {
            let ok = comp.get(at..at + out.len()) == Some(out);
            at += out.len();
            ok
        };
        if !matches!(d.push_capped(piece, false, idx == 0, &mut same), Ok(true)) {
            return false;
        }
    }
    if whole {
        let tight = at < 512;
        let mut same = |out: &[u8]| {
            let ok = comp.get(at..at + out.len()) == Some(out);
            at += out.len();
            ok
        };
        return matches!(d.push_capped(&[], true, tight, &mut same), Ok(true)) && at == comp.len();
    }
    true
}

pub fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for chunk in data.chunks(5552) {
        for &b in chunk {
            s1 += u32::from(b);
            s2 += s1;
        }
        s1 %= MOD;
        s2 %= MOD;
    }
    (s2 << 16) | s1
}

/// Standard IEEE CRC-32 computed via the statically linked zlib.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = unsafe { z::crc32(0, std::ptr::null(), 0) };
    for chunk in data.chunks(u32::MAX as usize / 2) {
        // SAFETY: `chunk` is valid for `chunk.len()` bytes and fits in `c_uint`.
        crc = unsafe { z::crc32(crc, chunk.as_ptr(), chunk.len() as c_uint) };
    }
    crc as u32
}

/// Reusable raw-deflate zlib state kept per thread so multi-entry ZIPs and
/// embedded-zlib containers avoid allocating and freeing zlib's hash tables
/// on every stream.
struct RawZlibScratch {
    inf: Option<Inflater>,
    defs: [Option<Deflater>; 10],
    io_buf: Vec<u8>,
}

impl RawZlibScratch {
    fn new() -> Self {
        Self {
            inf: None,
            defs: [None, None, None, None, None, None, None, None, None, None],
            io_buf: vec![0u8; 64 * 1024],
        }
    }

    fn inflate_raw_vec(&mut self, comp: &[u8], plain_limit: usize) -> Option<(usize, Vec<u8>)> {
        if self.inf.is_none() {
            let mut s = stream();
            let rc = unsafe {
                z::inflateInit2_(
                    &mut *s,
                    Wrap::Raw.window_bits(),
                    z::zlibVersion(),
                    STREAM_SIZE,
                )
            };
            if rc != z::Z_OK {
                return None;
            }
            self.inf = Some(Inflater(s));
        }
        let s = &mut *self.inf.as_mut()?.0;
        if unsafe { z::inflateReset(s) } != z::Z_OK {
            return None;
        }
        s.next_in = comp.as_ptr().cast_mut();
        s.avail_in = c_uint::try_from(comp.len()).ok()?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            s.next_out = self.io_buf.as_mut_ptr();
            s.avail_out = self.io_buf.len() as c_uint;
            let rc = unsafe { z::inflate(s, z::Z_NO_FLUSH) };
            let n = self.io_buf.len() - s.avail_out as usize;
            if out.len().saturating_add(n) > plain_limit {
                return None;
            }
            match rc {
                z::Z_STREAM_END => {
                    if out.is_empty() {
                        let used = s.total_in as usize;
                        if used < 16 || n < 16 {
                            return None;
                        }
                        return Some((used, self.io_buf[..n].to_vec()));
                    }
                    out.extend_from_slice(&self.io_buf[..n]);
                    break;
                }
                z::Z_OK => {
                    if n > 0 {
                        if out.is_empty() {
                            out.reserve((n.saturating_mul(4)).min(plain_limit).min(1 << 20));
                        }
                        out.extend_from_slice(&self.io_buf[..n]);
                    }
                }
                _ => return None,
            }
        }
        let used = s.total_in as usize;
        if used < 16 || out.len() < 16 {
            return None;
        }
        Some((used, out))
    }

    fn deflate_raw_matches_exact(&mut self, plain: &[u8], target_comp: &[u8], level: u8) -> bool {
        let idx = (level as usize).min(9);
        if self.defs[idx].is_none() {
            self.defs[idx] = Deflater::new(idx as u8, 8, Wrap::Raw);
        }
        let Some(def) = self.defs[idx].as_mut() else {
            return false;
        };
        let s = &mut *def.0;
        if unsafe { z::deflateReset(s) } != z::Z_OK {
            return false;
        }
        let mut in_off = 0usize;
        let mut out_off = 0usize;
        loop {
            let rem = &plain[in_off..];
            let feed = rem.len().min(1 << 20);
            let finish = in_off + feed >= plain.len();
            s.next_in = rem.as_ptr().cast_mut();
            s.avail_in = feed as c_uint;
            let flush = if finish { z::Z_FINISH } else { z::Z_NO_FLUSH };
            loop {
                let cap = if out_off < 512 {
                    512.min(self.io_buf.len())
                } else {
                    self.io_buf.len()
                };
                s.next_out = self.io_buf.as_mut_ptr();
                s.avail_out = cap as c_uint;
                let rc = unsafe { z::deflate(s, flush) };
                let n = cap - s.avail_out as usize;
                if out_off + n > target_comp.len()
                    || target_comp[out_off..out_off + n] != self.io_buf[..n]
                {
                    return false;
                }
                out_off += n;
                match rc {
                    z::Z_STREAM_END => return out_off == target_comp.len(),
                    z::Z_OK | z::Z_BUF_ERROR => {
                        if !finish && s.avail_in == 0 && s.avail_out != 0 {
                            break;
                        }
                        if rc == z::Z_BUF_ERROR && n == 0 {
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
            in_off += feed;
            if finish {
                return out_off == target_comp.len();
            }
        }
    }

    fn deflate_raw_to_vec(&mut self, plain: &[u8], level: u8) -> Result<Vec<u8>> {
        let idx = (level as usize).min(9);
        if self.defs[idx].is_none() {
            self.defs[idx] = Deflater::new(idx as u8, 8, Wrap::Raw);
        }
        let Some(def) = self.defs[idx].as_mut() else {
            bail!("bad deflate settings {level}/8");
        };
        let s = &mut *def.0;
        if unsafe { z::deflateReset(s) } != z::Z_OK {
            bail!("deflateReset failed");
        }
        let mut out = Vec::with_capacity(plain.len() / 2 + 64);
        let mut in_off = 0usize;
        loop {
            let rem = &plain[in_off..];
            let feed = rem.len().min(1 << 20);
            let finish = in_off + feed >= plain.len();
            s.next_in = rem.as_ptr().cast_mut();
            s.avail_in = feed as c_uint;
            let flush = if finish { z::Z_FINISH } else { z::Z_NO_FLUSH };
            loop {
                s.next_out = self.io_buf.as_mut_ptr();
                s.avail_out = self.io_buf.len() as c_uint;
                let rc = unsafe { z::deflate(s, flush) };
                let n = self.io_buf.len() - s.avail_out as usize;
                out.extend_from_slice(&self.io_buf[..n]);
                match rc {
                    z::Z_STREAM_END => return Ok(out),
                    z::Z_OK | z::Z_BUF_ERROR => {
                        if !finish && s.avail_in == 0 && s.avail_out != 0 {
                            break;
                        }
                        if rc == z::Z_BUF_ERROR && n == 0 {
                            bail!("deflate made no progress");
                        }
                    }
                    rc => bail!("deflate failed ({rc})"),
                }
            }
            in_off += feed;
            if finish {
                return Ok(out);
            }
        }
    }
}

thread_local! {
    static RAW_SCRATCH: std::cell::RefCell<RawZlibScratch> =
        std::cell::RefCell::new(RawZlibScratch::new());
}

/// Inflate a raw deflate stream into a `Vec`, returning `(consumed, plaintext)`.
pub fn inflate_raw_vec(comp: &[u8], plain_limit: usize) -> Option<(usize, Vec<u8>)> {
    RAW_SCRATCH.with(|cell| cell.borrow_mut().inflate_raw_vec(comp, plain_limit))
}

/// Deflate `plain` as raw deflate at `(level, mem = 8)` and verify byte-for-byte
/// equality with `target_comp`, aborting early on the first differing block.
pub fn deflate_raw_matches_exact(plain: &[u8], target_comp: &[u8], level: u8) -> bool {
    RAW_SCRATCH.with(|cell| {
        cell.borrow_mut()
            .deflate_raw_matches_exact(plain, target_comp, level)
    })
}

/// Deflate `plain` as raw deflate at `(level, mem = 8)` into a `Vec`.
pub fn deflate_raw_to_vec(plain: &[u8], level: u8) -> Result<Vec<u8>> {
    RAW_SCRATCH.with(|cell| cell.borrow_mut().deflate_raw_to_vec(plain, level))
}

struct Deflater(Box<z::z_stream>);

impl Deflater {
    fn new(level: u8, mem: u8, wrap: Wrap) -> Option<Self> {
        let mut s = stream();
        // SAFETY: as in `inflate`; zlib checks the parameters itself.
        let rc = unsafe {
            z::deflateInit2_(
                &mut *s,
                c_int::from(level),
                z::Z_DEFLATED,
                wrap.window_bits(),
                c_int::from(mem),
                z::Z_DEFAULT_STRATEGY,
                z::zlibVersion(),
                STREAM_SIZE,
            )
        };
        (rc == z::Z_OK).then(|| Self(s))
    }

    /// Feed `raw`, and with `finish` end the stream. `Ok(false)` if `sink`
    /// stopped it.
    fn push(
        &mut self,
        raw: &[u8],
        finish: bool,
        sink: &mut impl FnMut(&[u8]) -> bool,
    ) -> Result<bool> {
        self.push_capped(raw, finish, false, sink)
    }

    fn push_capped(
        &mut self,
        raw: &[u8],
        finish: bool,
        tight_prefix: bool,
        sink: &mut impl FnMut(&[u8]) -> bool,
    ) -> Result<bool> {
        let s = &mut *self.0;
        s.next_in = raw.as_ptr().cast_mut();
        s.avail_in = c_uint::try_from(raw.len())?;
        let flush = if finish { z::Z_FINISH } else { z::Z_NO_FLUSH };
        let mut buf = vec![0u8; 1 << 16];
        let mut first = tight_prefix;
        loop {
            let cap = if first { 512 } else { buf.len() };
            first = false;
            s.next_out = buf.as_mut_ptr();
            s.avail_out = cap as c_uint;
            // SAFETY: as in `inflate`.
            let rc = unsafe { z::deflate(s, flush) };
            let n = cap - s.avail_out as usize;
            if !sink(&buf[..n]) {
                return Ok(false);
            }
            match rc {
                z::Z_STREAM_END => return Ok(true),
                z::Z_OK | z::Z_BUF_ERROR => {
                    // Everything taken and nothing more to hand out.
                    if !finish && s.avail_in == 0 && s.avail_out != 0 {
                        return Ok(true);
                    }
                    if rc == z::Z_BUF_ERROR && n == 0 {
                        bail!("deflate made no progress");
                    }
                }
                rc => bail!("deflate failed ({rc})"),
            }
        }
    }
}

impl Drop for Deflater {
    fn drop(&mut self) {
        // SAFETY: initialised by `deflateInit2_` in `new`.
        unsafe { z::deflateEnd(&mut *self.0) };
    }
}

pub fn version() -> String {
    // SAFETY: zlib returns a static NUL-terminated string.
    unsafe { std::ffi::CStr::from_ptr(z::zlibVersion()) }
        .to_string_lossy()
        .into_owned()
}
