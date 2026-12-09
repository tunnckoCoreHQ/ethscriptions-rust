//! The protocol's data URI rule, shared by the oracles that need it. The
//! protocol specification, section "How to validate a dataURI"
//! (https://docs.ethscriptions.com/overview/protocol-specification), accepts a
//! text when `match && valid_base64_content?(match[:data], match[:extension])`,
//! where `match` is the first match of its Ruby pattern.

/// RFC 4648, section 4: the base64 alphabet.
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The first match of the pattern on the line: the place of the comma that
/// ends the header, and whether `;base64` comes right before that comma.
#[derive(Clone, Copy)]
pub struct Match {
    pub comma: usize,
    pub extension: bool,
}

/// Protocol rule: a first match without the extension is valid, and one with
/// it is valid when its data is strict base64.
pub fn accepts(text: &str) -> bool {
    let Some(line) = line(text) else {
        return false;
    };

    Matcher::first_match(line)
        .is_some_and(|found| !found.extension || strict_base64(&line[found.comma + 1..]))
}

/// The line: the text after `data:` up to its first newline. `\A` holds
/// `data:` at the start, no part before `(?<data>.*)` matches a newline, and
/// `.*` stops at one.
pub fn line(text: &str) -> Option<&[u8]> {
    let rest = text.strip_prefix("data:")?;
    rest.split('\n').next().map(str::as_bytes)
}

/// The first match: each choice of the pattern in the order that a
/// backtracking engine tries it. The line holds no newline, so `.` matches
/// each of its bytes. Every delimiter of the pattern is ASCII, so each place
/// where a `.+?` can stop is a character boundary.
pub struct Matcher<'a> {
    line: &'a [u8],
    /// The first match of the parameters and the rest of the pattern from each
    /// position. It depends on the position only.
    from: Vec<Option<Option<Match>>>,
}

impl Matcher<'_> {
    pub fn first_match(line: &[u8]) -> Option<Match> {
        let mut matcher = Matcher {
            line,
            from: vec![None; line.len() + 1],
        };

        matcher.media_type()
    }

    /// `(?<mimetype> .+? / .+? )?` comes first: the shortest type before a
    /// `/`, then the shortest subtype. Without a mimetype, the parameters
    /// start at once.
    fn media_type(&mut self) -> Option<Match> {
        let line = self.line;
        for slash in 1..line.len() {
            if line[slash] != b'/' {
                continue;
            }
            for end in slash + 2..=line.len() {
                if let Some(found) = self.parameters(end) {
                    return Some(found);
                }
            }
        }

        self.parameters(0)
    }

    /// `(?: ; .+? = .+? )*` tries one more parameter first, and then the rest
    /// of the pattern.
    fn parameters(&mut self, start: usize) -> Option<Match> {
        if let Some(known) = self.from[start] {
            return known;
        }

        let found = self.parameter(start).or_else(|| self.extension(start));
        self.from[start] = Some(found);
        found
    }

    /// One parameter, with the shortest name and then the shortest value.
    fn parameter(&mut self, start: usize) -> Option<Match> {
        let line = self.line;
        if line.get(start) != Some(&b';') {
            return None;
        }

        for equals in start + 2..line.len() {
            if line[equals] != b'=' {
                continue;
            }
            for end in equals + 2..=line.len() {
                if let Some(found) = self.parameters(end) {
                    return Some(found);
                }
            }
        }

        None
    }

    /// `(?<extension>;base64)?` comes before `,`, and `(?<data>.*)` takes the
    /// rest of the line.
    fn extension(&self, start: usize) -> Option<Match> {
        let rest = &self.line[start..];
        if rest.starts_with(b";base64,") {
            return Some(Match {
                comma: start + 7,
                extension: true,
            });
        }

        rest.starts_with(b",").then_some(Match {
            comma: start,
            extension: false,
        })
    }
}

fn base64_digit(byte: u8) -> Option<u32> {
    let value = match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    };

    Some(u32::from(value))
}

/// Strict base64: `encode(decode(data)) == data`. Decode reads each digit
/// before the padding as six bits and keeps the whole bytes, as a lenient
/// decoder does. A text that it cannot read is not base64.
fn strict_base64(data: &[u8]) -> bool {
    let digits = data
        .iter()
        .rposition(|&byte| byte != b'=')
        .map_or(0, |last| last + 1);
    let Some(values) = data[..digits]
        .iter()
        .map(|&byte| base64_digit(byte))
        .collect::<Option<Vec<u32>>>()
    else {
        return false;
    };

    let mut bytes = Vec::new();
    for group in values.chunks(4) {
        let bits =
            group.iter().fold(0, |bits, value| (bits << 6) | value) << (6 * (4 - group.len()));
        let [_, whole @ ..] = bits.to_be_bytes();
        bytes.extend_from_slice(&whole[..group.len() - 1]);
    }

    base64(&bytes).as_bytes() == data
}

/// RFC 4648, section 4: each group of three bytes is four digits of six bits,
/// and a last group of one or two bytes is two or three digits and then `=`.
pub fn base64(bytes: &[u8]) -> String {
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let bits = group
            .iter()
            .fold(0_usize, |bits, &byte| (bits << 8) | usize::from(byte))
            << (8 * (3 - group.len()));

        for digit in 0..4 {
            match digit <= group.len() {
                true => text.push(char::from(BASE64_ALPHABET[(bits >> (18 - 6 * digit)) & 63])),
                false => text.push('='),
            }
        }
    }

    text
}
