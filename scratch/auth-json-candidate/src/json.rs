//! Bounded original strict JSON grammar, not Gson compatibility.
use core::str;

pub const MAXIMUM_INPUT: usize = 65_536;
pub const MAXIMUM_DEPTH: usize = 16;
pub const MAXIMUM_TOKENS: usize = 512;
pub const MAXIMUM_DECODED: usize = 8192;
pub const MAXIMUM_STRING: usize = 4096;
pub const MAXIMUM_COMPARISONS: usize = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonLimits {
    pub input: usize,
    pub depth: usize,
    /// Object keys count separately from value nodes.
    pub tokens: usize,
    pub decoded: usize,
    pub string: usize,
    pub comparisons: usize,
}
impl Default for JsonLimits {
    fn default() -> Self {
        Self {
            input: MAXIMUM_INPUT,
            depth: MAXIMUM_DEPTH,
            tokens: MAXIMUM_TOKENS,
            decoded: MAXIMUM_DECODED,
            string: MAXIMUM_STRING,
            comparisons: MAXIMUM_COMPARISONS,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonError {
    InvalidLimits,
    InputLimit,
    Utf8,
    Syntax,
    Depth,
    Tokens,
    DecodedLimit,
    StringLimit,
    DuplicateKey,
    WorkLimit,
    AllocationCapacity,
}
#[derive(Clone, Copy)]
pub(crate) struct Span {
    start: usize,
    length: usize,
}
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Null,
    Boolean,
    Number,
    String(Span),
    Object,
    Array,
}
#[derive(Clone, Copy)]
pub(crate) struct Node {
    pub kind: Kind,
    pub first: Option<usize>,
    pub next: Option<usize>,
    key: Option<Span>,
}
pub struct Document {
    nodes: Vec<Node>,
    decoded: Vec<u8>,
}
impl core::fmt::Debug for Document {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Document { content: [redacted] }")
    }
}
impl Document {
    pub(crate) fn node(&self, index: usize) -> Node {
        self.nodes[index]
    }
    pub(crate) fn text(&self, span: Span) -> Result<&str, JsonError> {
        str::from_utf8(&self.decoded[span.start..span.start + span.length])
            .map_err(|_| JsonError::Utf8)
    }
    pub(crate) fn key(&self, index: usize) -> Result<&str, JsonError> {
        self.text(self.nodes[index].key.ok_or(JsonError::Syntax)?)
    }
    pub(crate) fn fields(
        &self,
        index: usize,
        allowed: &[&str],
    ) -> Result<(), crate::CandidateError> {
        self.fields_with_optional(index, allowed, &[])
    }
    /// Duplicate decoded keys are already rejected by the bounded JSON parser.
    pub(crate) fn fields_with_optional(
        &self,
        index: usize,
        required: &[&str],
        optional: &[&str],
    ) -> Result<(), crate::CandidateError> {
        if !matches!(self.node(index).kind, Kind::Object) {
            return Err(crate::CandidateError::Schema);
        }
        let mut child = self.node(index).first;
        let mut count = 0;
        while let Some(index) = child {
            let key = self.key(index)?;
            if required.contains(&key) {
                count += 1;
            } else if !optional.contains(&key) {
                return Err(crate::CandidateError::Schema);
            }
            child = self.node(index).next;
        }
        if count != required.len() {
            return Err(crate::CandidateError::Schema);
        }
        Ok(())
    }
    pub(crate) fn field(&self, parent: usize, key: &str) -> Result<usize, crate::CandidateError> {
        self.optional_field(parent, key)?
            .ok_or(crate::CandidateError::Schema)
    }
    pub(crate) fn optional_field(
        &self,
        parent: usize,
        key: &str,
    ) -> Result<Option<usize>, crate::CandidateError> {
        if !matches!(self.node(parent).kind, Kind::Object) {
            return Err(crate::CandidateError::Schema);
        }
        let mut child = self.node(parent).first;
        while let Some(index) = child {
            if self.key(index)? == key {
                return Ok(Some(index));
            }
            child = self.node(index).next;
        }
        Ok(None)
    }
    pub(crate) fn string(&self, index: usize) -> Result<&str, crate::CandidateError> {
        match self.node(index).kind {
            Kind::String(span) => Ok(self.text(span)?),
            _ => Err(crate::CandidateError::Schema),
        }
    }
}
struct Parser<'a> {
    input: &'a [u8],
    offset: usize,
    limits: JsonLimits,
    tokens: usize,
    work: usize,
    document: Document,
}
pub fn parse(input: &[u8], limits: JsonLimits) -> Result<Document, JsonError> {
    if limits.input > MAXIMUM_INPUT
        || limits.depth > MAXIMUM_DEPTH
        || limits.tokens > MAXIMUM_TOKENS
        || limits.decoded > MAXIMUM_DECODED
        || limits.string > MAXIMUM_STRING
        || limits.comparisons > MAXIMUM_COMPARISONS
    {
        return Err(JsonError::InvalidLimits);
    }
    if input.len() > limits.input {
        return Err(JsonError::InputLimit);
    }
    str::from_utf8(input).map_err(|_| JsonError::Utf8)?;
    let mut nodes = Vec::new();
    nodes
        .try_reserve_exact(limits.tokens)
        .map_err(|_| JsonError::AllocationCapacity)?;
    let mut decoded = Vec::new();
    decoded
        .try_reserve_exact(limits.decoded)
        .map_err(|_| JsonError::AllocationCapacity)?;
    let mut parser = Parser {
        input,
        offset: 0,
        limits,
        tokens: 0,
        work: 0,
        document: Document { nodes, decoded },
    };
    parser.space();
    parser.value(1)?;
    parser.space();
    if parser.offset != input.len() {
        return Err(JsonError::Syntax);
    }
    Ok(parser.document)
}
impl Parser<'_> {
    fn space(&mut self) {
        while self
            .input
            .get(self.offset)
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        {
            self.offset += 1;
        }
    }
    fn token(&mut self) -> Result<(), JsonError> {
        if self.tokens == self.limits.tokens {
            return Err(JsonError::Tokens);
        }
        self.tokens += 1;
        Ok(())
    }
    fn byte(&mut self, expected: u8) -> Result<(), JsonError> {
        if self.input.get(self.offset) != Some(&expected) {
            return Err(JsonError::Syntax);
        }
        self.offset += 1;
        Ok(())
    }
    fn emit(&mut self, start: usize, bytes: &[u8]) -> Result<(), JsonError> {
        let length = self
            .document
            .decoded
            .len()
            .checked_add(bytes.len())
            .ok_or(JsonError::DecodedLimit)?;
        if length - start > self.limits.string {
            return Err(JsonError::StringLimit);
        }
        if length > self.limits.decoded {
            return Err(JsonError::DecodedLimit);
        }
        self.document.decoded.extend_from_slice(bytes);
        Ok(())
    }
    fn hex4(&mut self) -> Result<u16, JsonError> {
        let mut value = 0_u16;
        for _ in 0..4 {
            let byte = *self.input.get(self.offset).ok_or(JsonError::Syntax)?;
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => return Err(JsonError::Syntax),
            };
            value = value * 16 + u16::from(digit);
            self.offset += 1;
        }
        Ok(value)
    }
    fn string(&mut self) -> Result<Span, JsonError> {
        self.byte(b'"')?;
        let start = self.document.decoded.len();
        loop {
            let byte = *self.input.get(self.offset).ok_or(JsonError::Syntax)?;
            self.offset += 1;
            match byte {
                b'"' => {
                    return Ok(Span {
                        start,
                        length: self.document.decoded.len() - start,
                    });
                }
                0..=31 => return Err(JsonError::Syntax),
                b'\\' => {
                    let escape = *self.input.get(self.offset).ok_or(JsonError::Syntax)?;
                    self.offset += 1;
                    match escape {
                        b'"' | b'\\' | b'/' => self.emit(start, &[escape])?,
                        b'b' => self.emit(start, &[8])?,
                        b'f' => self.emit(start, &[12])?,
                        b'n' => self.emit(start, b"\n")?,
                        b'r' => self.emit(start, b"\r")?,
                        b't' => self.emit(start, b"\t")?,
                        b'u' => {
                            let first = self.hex4()?;
                            let code = if (0xd800..=0xdbff).contains(&first) {
                                self.byte(b'\\')?;
                                self.byte(b'u')?;
                                let low = self.hex4()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err(JsonError::Syntax);
                                }
                                0x10000 + (u32::from(first) - 0xd800) * 1024 + u32::from(low)
                                    - 0xdc00
                            } else if (0xdc00..=0xdfff).contains(&first) {
                                return Err(JsonError::Syntax);
                            } else {
                                u32::from(first)
                            };
                            let character = char::from_u32(code).ok_or(JsonError::Syntax)?;
                            let mut raw = [0; 4];
                            self.emit(start, character.encode_utf8(&mut raw).as_bytes())?;
                        }
                        _ => return Err(JsonError::Syntax),
                    }
                }
                _ => self.emit(start, &[byte])?,
            }
        }
    }
    fn literal(&mut self, bytes: &[u8]) -> Result<(), JsonError> {
        if self.input.get(self.offset..self.offset + bytes.len()) != Some(bytes) {
            return Err(JsonError::Syntax);
        }
        self.offset += bytes.len();
        Ok(())
    }
    fn digits(&mut self) -> Result<(), JsonError> {
        let start = self.offset;
        while self.input.get(self.offset).is_some_and(u8::is_ascii_digit) {
            self.offset += 1;
        }
        if start == self.offset {
            return Err(JsonError::Syntax);
        }
        Ok(())
    }
    fn number(&mut self) -> Result<(), JsonError> {
        if self.input.get(self.offset) == Some(&b'-') {
            self.offset += 1;
        }
        match self.input.get(self.offset) {
            Some(b'0') => self.offset += 1,
            Some(b'1'..=b'9') => self.digits()?,
            _ => return Err(JsonError::Syntax),
        }
        if self.input.get(self.offset) == Some(&b'.') {
            self.offset += 1;
            self.digits()?;
        }
        if self
            .input
            .get(self.offset)
            .is_some_and(|b| matches!(b, b'e' | b'E'))
        {
            self.offset += 1;
            if self
                .input
                .get(self.offset)
                .is_some_and(|b| matches!(b, b'+' | b'-'))
            {
                self.offset += 1;
            }
            self.digits()?;
        }
        Ok(())
    }
    fn value(&mut self, depth: usize) -> Result<usize, JsonError> {
        if depth > self.limits.depth {
            return Err(JsonError::Depth);
        }
        self.token()?;
        let index = self.document.nodes.len();
        self.document.nodes.push(Node {
            kind: Kind::Null,
            first: None,
            next: None,
            key: None,
        });
        let kind = match self.input.get(self.offset) {
            Some(b'"') => Kind::String(self.string()?),
            Some(b'n') => {
                self.literal(b"null")?;
                Kind::Null
            }
            Some(b't') => {
                self.literal(b"true")?;
                Kind::Boolean
            }
            Some(b'f') => {
                self.literal(b"false")?;
                Kind::Boolean
            }
            Some(b'-' | b'0'..=b'9') => {
                self.number()?;
                Kind::Number
            }
            Some(b'{') => {
                self.container(index, depth, true)?;
                Kind::Object
            }
            Some(b'[') => {
                self.container(index, depth, false)?;
                Kind::Array
            }
            _ => return Err(JsonError::Syntax),
        };
        self.document.nodes[index].kind = kind;
        Ok(index)
    }
    fn container(&mut self, owner: usize, depth: usize, object: bool) -> Result<(), JsonError> {
        self.offset += 1;
        self.space();
        let close = if object { b'}' } else { b']' };
        if self.input.get(self.offset) == Some(&close) {
            self.offset += 1;
            return Ok(());
        }
        let mut last: Option<usize> = None;
        loop {
            let key = if object {
                self.token()?;
                let key = self.string()?;
                let mut prior = self.document.nodes[owner].first;
                while let Some(index) = prior {
                    let old = self.document.nodes[index].key.ok_or(JsonError::Syntax)?;
                    let charge = old.length.min(key.length) + 1;
                    self.work = self.work.checked_add(charge).ok_or(JsonError::WorkLimit)?;
                    if self.work > self.limits.comparisons {
                        return Err(JsonError::WorkLimit);
                    }
                    if self.document.text(old)? == self.document.text(key)? {
                        return Err(JsonError::DuplicateKey);
                    }
                    prior = self.document.nodes[index].next;
                }
                self.space();
                self.byte(b':')?;
                self.space();
                Some(key)
            } else {
                None
            };
            let child = self.value(depth + 1)?;
            self.document.nodes[child].key = key;
            if let Some(prior) = last {
                self.document.nodes[prior].next = Some(child);
            } else {
                self.document.nodes[owner].first = Some(child);
            }
            last = Some(child);
            self.space();
            if self.input.get(self.offset) == Some(&close) {
                self.offset += 1;
                return Ok(());
            }
            self.byte(b',')?;
            self.space();
        }
    }
}
