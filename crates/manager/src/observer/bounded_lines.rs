//! Lines read within a bound, for the journal's children.

use std::io::{self, BufRead, Read};

/// A `BufRead` over `R` whose `read_line` never holds more than `max` bytes of
/// a line: a longer line is read to its end in pieces and dropped, and
/// `read_line` answers an empty line (`"\n"`) for it, so the caller's parse
/// skips it and the stream goes on.
pub struct BoundedLines<R> {
    inner: R,
    max: usize,
    /// The last `read_line` dropped a line over the bound whole: the tail's
    /// read marks its answer `truncated` for it (ARCHITECTURE.md "Amended
    /// after the built observer met LV4's tests").
    dropped: bool,
}

impl<R: BufRead> BoundedLines<R> {
    pub fn new(inner: R, max: usize) -> Self {
        BoundedLines {
            inner,
            max,
            dropped: false,
        }
    }

    /// Whether the last `read_line` dropped a line over the bound whole (it
    /// answers an empty line for it). Asked by the journal's tail, Linux's.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn dropped_last(&self) -> bool {
        self.dropped
    }
}

impl<R: BufRead> Read for BoundedLines<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}
impl<R: BufRead> BufRead for BoundedLines<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.inner.fill_buf()
    }
    fn consume(&mut self, n: usize) {
        self.inner.consume(n)
    }
    fn read_line(&mut self, buf: &mut String) -> io::Result<usize> {
        let start = buf.len();
        // The line's bytes, held only while the line stays within the bound.
        let mut held: Vec<u8> = Vec::new();
        let mut over = false;
        let mut ended = false;
        while !ended {
            let avail = self.inner.fill_buf()?;
            if avail.is_empty() {
                break;
            }
            let cut = avail.iter().position(|&b| b == b'\n');
            let take = match cut {
                Some(pos) => pos + 1,
                None => avail.len(),
            };
            let content = take - usize::from(cut.is_some());
            if !over && held.len() + content > self.max {
                over = true;
            }
            if !over {
                held.extend_from_slice(&avail[..take]);
            }
            self.inner.consume(take);
            ended = cut.is_some();
        }
        if over {
            // The dropped line: an empty line, which the caller's parse skips.
            self.dropped = true;
            buf.push('\n');
            return Ok(1);
        }
        self.dropped = false;
        if held.is_empty() {
            return Ok(0);
        }
        buf.push_str(&String::from_utf8_lossy(&held));
        Ok(buf.len() - start)
    }
}
