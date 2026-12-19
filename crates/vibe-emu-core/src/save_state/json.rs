//! The v1 payload is JSON. Decode straight into the known machine fields so a
//! framebuffer needs one pixel buffer, without a tree of JSON values. Only
//! skipping unknown fields recurses according to the input, with a depth bound.
use super::{MAX_STATE_BYTES, invalid};
use std::{borrow::Cow, cell::Cell, fmt::Write, io, str::FromStr};

pub(crate) trait State: Sized {
    fn write(&self, out: &mut String);
    fn read(input: &mut Reader<'_>) -> io::Result<Self>;
}

pub(crate) fn decode<T: State>(bytes: &[u8]) -> io::Result<T> {
    let mut input = Reader {
        rest: std::str::from_utf8(bytes).map_err(|_| invalid("State is not UTF-8"))?,
        allocation_left: MAX_STATE_BYTES,
    };
    let result = T::read(&mut input)?;
    input.space();
    if !input.rest.is_empty() {
        return Err(invalid("Trailing data in save state"));
    }
    Ok(result)
}

pub(crate) struct Reader<'a> {
    rest: &'a str,
    // Bound aggregate vector storage, including short encodings of large types.
    allocation_left: usize,
}

impl<'a> Reader<'a> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
    }

    fn take(&mut self, token: &str) -> bool {
        if let Some(tail) = self.rest.strip_prefix(token) {
            self.rest = tail;
            true
        } else {
            false
        }
    }

    pub(crate) fn expect(&mut self, token: &str) -> io::Result<()> {
        self.space();
        if self.take(token) {
            Ok(())
        } else {
            Err(invalid("Unexpected token in save state"))
        }
    }

    fn hex_quad(&mut self) -> io::Result<u16> {
        let digits = self
            .rest
            .get(..4)
            .filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| invalid("Invalid Unicode escape"))?;
        self.rest = &self.rest[4..];
        Ok(u16::from_str_radix(digits, 16).unwrap())
    }

    fn escape(&mut self) -> io::Result<char> {
        let escaped = self
            .rest
            .chars()
            .next()
            .ok_or_else(|| invalid("Truncated escape"))?;
        self.rest = &self.rest[escaped.len_utf8()..];
        match escaped {
            '"' | '\\' | '/' => Ok(escaped),
            'b' => Ok('\x08'),
            'f' => Ok('\x0c'),
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            'u' => {
                let first = self.hex_quad()?;
                let mut code = u32::from(first);
                if (0xd800..=0xdbff).contains(&first) {
                    if !self.take("\\u") {
                        return Err(invalid("Missing low surrogate"));
                    }
                    let low = self.hex_quad()?;
                    if !(0xdc00..=0xdfff).contains(&low) {
                        return Err(invalid("Invalid low surrogate"));
                    }
                    code = 0x10000 + ((code - 0xd800) << 10) + u32::from(low - 0xdc00);
                }
                char::from_u32(code).ok_or_else(|| invalid("Invalid Unicode scalar"))
            }
            _ => Err(invalid("Unknown escape in save state")),
        }
    }

    pub(crate) fn string(&mut self) -> io::Result<Cow<'a, str>> {
        self.expect("\"")?;
        let mut text = String::new();
        loop {
            let end = self
                .rest
                .bytes()
                .position(|b| b < 0x20 || matches!(b, b'"' | b'\\'))
                .ok_or_else(|| invalid("Unterminated state string"))?;
            let (part, tail) = self.rest.split_at(end);
            self.rest = &tail[1..];
            match tail.as_bytes()[0] {
                b'"' if text.is_empty() => return Ok(Cow::Borrowed(part)),
                b'"' => {
                    text.push_str(part);
                    return Ok(Cow::Owned(text));
                }
                b'\\' => {
                    text.push_str(part);
                    text.push(self.escape()?);
                }
                _ => return Err(invalid("Control character in state string")),
            }
        }
    }

    pub(crate) fn variant(&mut self) -> io::Result<(Cow<'a, str>, bool)> {
        self.space();
        let payload = self.take("{");
        let tag = self.string()?;
        if payload {
            self.expect(":")?;
        }
        Ok((tag, payload))
    }

    fn digits(&mut self) -> io::Result<()> {
        let count = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        if count == 0 {
            return Err(invalid("Expected a decimal digit"));
        }
        self.rest = &self.rest[count..];
        Ok(())
    }

    fn number(&mut self) -> io::Result<&'a str> {
        self.space();
        let start = self.rest;
        self.take("-");
        if !self.take("0") {
            self.digits()?;
        }
        if self.take(".") {
            self.digits()?;
        }
        if self.take("e") || self.take("E") {
            if !self.take("-") {
                self.take("+");
            }
            self.digits()?;
        }
        Ok(&start[..start.len() - self.rest.len()])
    }

    fn parse<T: FromStr>(&mut self) -> io::Result<T> {
        self.number()?
            .parse()
            .map_err(|_| invalid("Invalid number or value out of range"))
    }

    fn sequence(
        &mut self,
        open: &str,
        close: &str,
        mut item: impl FnMut(&mut Self) -> io::Result<()>,
    ) -> io::Result<()> {
        self.expect(open)?;
        self.space();
        if !self.take(close) {
            loop {
                item(self)?;
                self.space();
                if self.take(close) {
                    break;
                }
                self.expect(",")?;
            }
        }
        Ok(())
    }

    pub(crate) fn object(
        &mut self,
        mut field: impl FnMut(&str, &mut Self) -> io::Result<()>,
    ) -> io::Result<()> {
        self.sequence("{", "}", |input| {
            let key = input.string()?;
            input.expect(":")?;
            field(&key, input)
        })
    }

    pub(crate) fn field<T: State>(&mut self, slot: &mut Option<T>) -> io::Result<()> {
        if slot.is_some() {
            return Err(invalid("Duplicate state field"));
        }
        *slot = Some(T::read(self)?);
        Ok(())
    }

    pub(crate) fn skip(&mut self, depth: u8) -> io::Result<()> {
        if depth == 0 {
            return Err(invalid("State nesting limit exceeded"));
        }
        self.space();
        match self.rest.as_bytes().first() {
            Some(b'{') => self.object(|_, input| input.skip(depth - 1)),
            Some(b'[') => self.sequence("[", "]", |input| input.skip(depth - 1)),
            Some(b'"') => self.string().map(drop),
            Some(b'n') => self.expect("null"),
            Some(b't' | b'f') => bool::read(self).map(drop),
            _ => self.number().map(drop),
        }
    }
}

pub(crate) fn field(out: &mut String, key: &str, value: &impl State) {
    if !out.ends_with('{') {
        out.push(',');
    }
    // Only compile-time field and variant names reach this function.
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    value.write(out);
}

pub(crate) fn required<T>(field: Option<T>, name: &str) -> io::Result<T> {
    field.ok_or_else(|| invalid(&format!("Missing state field {name}")))
}

impl State for String {
    fn write(&self, out: &mut String) {
        out.push('"');
        for c in self.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\x08' => out.push_str("\\b"),
                '\x0c' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\0'..='\x1f' => write!(out, "\\u{:04x}", c as u32).unwrap(),
                _ => out.push(c),
            }
        }
        out.push('"');
    }

    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        Ok(input.string()?.into_owned())
    }
}

impl State for bool {
    fn write(&self, out: &mut String) {
        out.push_str(if *self { "true" } else { "false" });
    }

    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        input.space();
        if input.take("true") {
            Ok(true)
        } else {
            input.expect("false")?;
            Ok(false)
        }
    }
}

macro_rules! integers {
    ($($ty:ty),+) => {
        $(impl State for $ty {
            fn write(&self, out: &mut String) {
                write!(out, "{self}").unwrap();
            }
            fn read(input: &mut Reader<'_>) -> io::Result<Self> {
                input.parse()
            }
        })+
    };
}
integers!(u8, u16, u32, u64, usize, i16, i32);

impl State for f32 {
    fn write(&self, out: &mut String) {
        write!(out, "{self:?}").unwrap();
    }

    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        let n: f32 = input.parse()?;
        if !n.is_finite() {
            return Err(invalid("Non-finite audio sample"));
        }
        Ok(n)
    }
}

impl<T: State> State for Option<T> {
    fn write(&self, out: &mut String) {
        match self {
            None => out.push_str("null"),
            Some(value) => value.write(out),
        }
    }
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        input.space();
        if input.take("null") {
            Ok(None)
        } else {
            T::read(input).map(Some)
        }
    }
}

impl<T: State> State for Box<T> {
    fn write(&self, out: &mut String) {
        (**self).write(out);
    }
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        T::read(input).map(Box::new)
    }
}

impl<T: State + Copy> State for Cell<T> {
    fn write(&self, out: &mut String) {
        self.get().write(out);
    }
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        T::read(input).map(Cell::new)
    }
}

impl<A: State, B: State> State for (A, B) {
    fn write(&self, out: &mut String) {
        out.push('[');
        self.0.write(out);
        out.push(',');
        self.1.write(out);
        out.push(']');
    }
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        input.expect("[")?;
        let a = A::read(input)?;
        input.expect(",")?;
        let b = B::read(input)?;
        input.expect("]")?;
        Ok((a, b))
    }
}

fn write_array<T: State>(out: &mut String, values: &[T]) {
    out.push('[');
    for (i, item) in values.iter().enumerate() {
        if i != 0 {
            out.push(',');
        }
        item.write(out);
    }
    out.push(']');
}

impl<T: State> State for Vec<T> {
    fn write(&self, out: &mut String) {
        write_array(out, self);
    }
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        let mut items = Vec::new();
        input.sequence("[", "]", |r| {
            r.allocation_left = r
                .allocation_left
                .checked_sub(size_of::<T>())
                .ok_or_else(|| invalid("State vector storage limit exceeded"))?;
            items.push(T::read(r)?);
            Ok(())
        })?;
        Ok(items)
    }
}

impl<T: State, const N: usize> State for [T; N] {
    fn write(&self, out: &mut String) {
        write_array(out, self);
    }
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        fn length_error(found: usize, expected: usize) -> io::Error {
            invalid(&format!(
                "invalid length {found}, expected an array of {expected} elements"
            ))
        }
        // The format supplies no allocation length. Reject a surplus element
        // immediately and keep large pixel arrays on the heap during decoding.
        let mut items = Vec::with_capacity(N);
        input.sequence("[", "]", |r| {
            if items.len() == N {
                return Err(length_error(N + 1, N));
            }
            items.push(T::read(r)?);
            Ok(())
        })?;
        items
            .try_into()
            .map_err(|short: Vec<T>| length_error(short.len(), N))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/save_state/json.rs"]
mod tests;
