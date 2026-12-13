//! Validate an RFC 8259 object without normalizing or allocating its contents.
use super::{Error, MAX_BYTES, Result};
pub(super) fn validate(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::Limit);
    }
    std::str::from_utf8(bytes).map_err(|_| Error::Json)?;
    let mut p = Parser(bytes);
    p.space();
    if !p.0.starts_with(b"{") {
        return Err(Error::Json);
    }
    p.value(0)?;
    p.space();
    if !p.0.is_empty() {
        return Err(Error::Json);
    }
    Ok(())
}
struct Parser<'a>(&'a [u8]);
impl Parser<'_> {
    fn eat(&mut self, token: &[u8]) -> bool {
        if let Some(rest) = self.0.strip_prefix(token) {
            self.0 = rest;
            true
        } else {
            false
        }
    }
    fn space(&mut self) {
        while matches!(self.0.first(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.0 = &self.0[1..]
        }
    }
    fn byte(&mut self) -> Result<u8> {
        let (b, rest) = self.0.split_first().ok_or(Error::Json)?;
        self.0 = rest;
        Ok(*b)
    }
    fn string(&mut self) -> Result<()> {
        if !self.eat(b"\"") {
            return Err(Error::Json);
        }
        loop {
            match self.byte()? {
                b'"' => return Ok(()),
                0..=31 => return Err(Error::Json),
                b'\\' => match self.byte()? {
                    b'u' => {
                        for _ in 0..4 {
                            if !self.byte()?.is_ascii_hexdigit() {
                                return Err(Error::Json);
                            }
                        }
                    }
                    b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => (),
                    _ => return Err(Error::Json),
                },
                _ => (),
            }
        }
    }
    fn digits(&mut self) -> Result<()> {
        if !self.byte()?.is_ascii_digit() {
            return Err(Error::Json);
        }
        while self.0.first().is_some_and(u8::is_ascii_digit) {
            self.0 = &self.0[1..]
        }
        Ok(())
    }
    fn value(&mut self, depth: usize) -> Result<()> {
        if depth > 64 {
            return Err(Error::Limit);
        }
        self.space();
        let object = self.eat(b"{");
        if object || self.eat(b"[") {
            let end = if object { b"}" } else { b"]" };
            self.space();
            if self.eat(end) {
                return Ok(());
            }
            loop {
                if object {
                    self.space();
                    self.string()?;
                    self.space();
                    if !self.eat(b":") {
                        return Err(Error::Json);
                    }
                }
                self.value(depth + 1)?;
                self.space();
                if self.eat(end) {
                    return Ok(());
                }
                if !self.eat(b",") {
                    return Err(Error::Json);
                }
            }
        }
        if self.0.starts_with(b"\"") {
            return self.string();
        }
        if self.eat(b"true") || self.eat(b"false") || self.eat(b"null") {
            return Ok(());
        }
        self.eat(b"-");
        if !self.eat(b"0") {
            self.digits()?
        }
        if self.eat(b".") {
            self.digits()?
        }
        if self.eat(b"e") || self.eat(b"E") {
            if !self.eat(b"-") {
                self.eat(b"+");
            }
            self.digits()?
        }
        Ok(())
    }
}
