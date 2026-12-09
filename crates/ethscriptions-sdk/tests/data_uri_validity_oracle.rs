//! This oracle owns the answer of `is_valid_data_uri(text)`: true exactly
//! when the Ethscriptions protocol accepts `text` as a data URI, and false for
//! every other text. It owns that function in `src/validate.rs`.
//!
//! ```text
//! is_valid_data_uri("data:text/plain;badparam,hello")  // true
//! is_valid_data_uri("data:image/png;base64,iVBOR")     // false, because "iVBOR" is not strict base64
//! is_valid_data_uri("data:;base64,bD5=")               // false, because "bD5=" encodes back as "bD4="
//! is_valid_data_uri("data:;base64,x=y,z")              // true
//! is_valid_data_uri("data:noslash,hello")              // false
//! ```
//!
//! The text `data:;base64,bD5=` is not valid, so what does
//! `data:;base64,x=y,z` give? A validator that ends the header at the first
//! comma finds `;base64`, and rejects `x=y,z` as base64. The protocol reads
//! `;base64,x=y` as a parameter, and the data `z` needs no check.
//!
//! The protocol specification, section "How to validate a dataURI"
//! (https://docs.ethscriptions.com/overview/protocol-specification), says:
//! "Any method functionally equivalent to this Ruby class will work. Note that
//! any syntactically valid mimetype is allowed." The class calls a text valid
//! when `match && valid_base64_content?(match[:data], match[:extension])`,
//! where `match` is `REGEXP.match(uri)` with this pattern:
//!
//! ```text
//! %r{
//!   \Adata:
//!   (?<mediatype>
//!     (?<mimetype> .+? / .+? )?
//!     (?<parameters> (?: ; .+? = .+? )* )
//!   )?
//!   (?<extension>;base64)?
//!   ,
//!   (?<data>.*)
//! }x
//! ```
//!
//! Three parts decide the answer. The line: without the `m` flag, Ruby's `.`
//! "matches any character except a newline", and the pattern has no end
//! anchor, so the header and its comma lie before the first newline, and the
//! data ends there. The first match: Ruby's engine backtracks, so an optional
//! group and `*` try one more first, and `.+?` tries the fewest characters
//! first ("In lazy matching, the minimum number of occurrences are matched").
//! A `.+?` can hold `,`, `;`, `/`, and `=`, so the comma that ends the header
//! is not always the first comma. Strict base64: "Base64 decoding is done
//! according to RFC 4648 and is "strict." ... `encode(decode(b64_string)) ==
//! b64_string` must be true." The page's own case is `bD5=`, which a lenient
//! decoder reads as `l>`, and `l>` encodes as `bD4=`.
//!
//! Protocol rule. For every text, `is_valid_data_uri` is false when the
//! pattern has no match, true when its first match holds no `;base64`
//! extension, and otherwise true exactly when the data of that match is strict
//! base64. Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09:
//! `is_valid_data_uri` is true exactly when the protocol's rule accepts the
//! string. A caller that breaks this law accepts calldata that creates no
//! ethscription, or rejects calldata that creates one.
//!
//! The model reads only the history. It runs the pattern on the line with a
//! matcher of its own, which tries each choice in the order above, and it
//! decodes base64 with a digit `match` and encodes it with a table of its own.
//! The property generates texts from parts: a scheme, a header of types, `/`,
//! `;`, `=`, `,`, `;base64`, a newline, and a multi-byte character, the
//! extension in half of them, the comma, and data of strict base64, lenient
//! base64, and other text. It also generates arbitrary strings. Its constructed histories reach each kind of
//! first match, a comma inside the header, the extension inside the header, a
//! newline in the header and in the data, and empty data. The driver records
//! the answer, and the check compares it exactly. A matcher that is a reading
//! of the first match in closed form, such as "the first `/`, then the first
//! place where the rest can match", is the other form of this model.
//!
//! The oracle does not establish the following. The page removes null bytes
//! when it reads calldata as UTF-8, before this rule, and `is_valid_data_uri`
//! gets a string, so the oracle reads `\0` as a character like any other.
//! Generated texts hold at most 6 header parts and 3 data parts, and the
//! arbitrary strings at most 16 characters.

use ethscriptions_sdk::validate::is_valid_data_uri;
use orckales_core::proptest::collection::vec;
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, differs,
    oracle_property,
};

const PROTOCOL_RULE: &str = "protocol rule";

const NOT_A_DATA_URI: &str = "no data prefix";
const NO_MATCH: &str = "no match";
const A_TEXT_MATCH: &str = "a match without the extension";
const STRICT_BASE64: &str = "strict base64";
const LENIENT_BASE64: &str = "lenient base64";
const NO_BASE64_DATA: &str = "the extension and no data";
const AN_EMPTY_HEADER: &str = "an empty header";
const A_LATER_COMMA: &str = "a comma inside the header";
const THE_EXTENSION_IN_THE_HEADER: &str = "the extension inside the header";
const A_NEWLINE: &str = "a newline";
const A_MULTI_BYTE_CHARACTER: &str = "a multi-byte character";

/// RFC 4648, section 4: the base64 alphabet.
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";

/// Header parts: the pieces of a media type, each delimiter of the pattern,
/// the extension, a newline, a space, and a multi-byte character.
const HEADER_PARTS: &[&str] = &[
    "text",
    "plain",
    "image/png",
    "/",
    ";",
    "=",
    ",",
    ";base64",
    "base64",
    "charset=utf-8",
    "rule=esip6",
    "x",
    "\n",
    "é",
    " ",
];

/// Data parts: strict base64, base64 that is not strict, and other text.
const DATA_PARTS: &[&str] = &[
    "SGVsbG8=", "bD4=", "AAAA", "bD5=", "SGVsbG8", "iVBOR", "=", "a=b", ",", ";base64,", "\n", "€",
    "hello", "%20",
];

/// The first match of the pattern on the line: the place of the comma that
/// ends the header, and whether `;base64` comes right before that comma.
#[derive(Clone, Copy)]
struct Match {
    comma: usize,
    extension: bool,
}

/// The line: the text after `data:` up to its first newline. `\A` holds
/// `data:` at the start, no part before `(?<data>.*)` matches a newline, and
/// `.*` stops at one.
fn line(text: &str) -> Option<&[u8]> {
    let rest = text.strip_prefix("data:")?;
    rest.split('\n').next().map(str::as_bytes)
}

/// The first match: each choice of the pattern in the order that a
/// backtracking engine tries it. The line holds no newline, so `.` matches
/// each of its bytes. Every delimiter of the pattern is ASCII, so each place
/// where a `.+?` can stop is a character boundary.
struct Matcher<'a> {
    line: &'a [u8],
    /// The first match of the parameters and the rest of the pattern from each
    /// position. It depends on the position only.
    from: Vec<Option<Option<Match>>>,
}

impl Matcher<'_> {
    fn first_match(line: &[u8]) -> Option<Match> {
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
fn base64(bytes: &[u8]) -> String {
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

struct Validity;

impl Oracle for Validity {
    type History = String;
    type Expected = bool;

    /// Protocol rule: `match && valid_base64_content?(match[:data],
    /// match[:extension])`, so a first match without the extension is valid,
    /// and one with it is valid when its data is strict base64.
    fn model(&self, text: &String, _trace: &Trace) -> bool {
        let Some(line) = line(text) else {
            return false;
        };

        Matcher::first_match(line)
            .is_some_and(|found| !found.extension || strict_base64(&line[found.comma + 1..]))
    }

    fn driver(&self, text: &String, observe: &mut Observer) {
        observe.observe("valid", is_valid_data_uri(text));
    }

    fn check(&self, _text: &String, trace: &Trace, valid: &bool) -> Verdict {
        differs("valid", PROTOCOL_RULE, trace.first("valid"), Some(valid))
    }

    fn reached(&self, text: &String, _trace: &Trace, valid: &bool) -> Vec<String> {
        let data_prefix = text.starts_with("data:");
        let line = line(text).unwrap_or_default();
        let found = Matcher::first_match(line);
        let extension = found.is_some_and(|found| found.extension);
        let first_comma = line.iter().position(|&byte| byte == b',');
        let header_extension = |found: Match| {
            !found.extension
                && line[..found.comma]
                    .windows(7)
                    .any(|part| part == b";base64")
        };

        entered(&[
            (NOT_A_DATA_URI, !data_prefix),
            (NO_MATCH, data_prefix && found.is_none()),
            (A_TEXT_MATCH, found.is_some() && !extension),
            (STRICT_BASE64, extension && *valid),
            (LENIENT_BASE64, extension && !*valid),
            (
                NO_BASE64_DATA,
                found.is_some_and(|found| found.extension && found.comma + 1 == line.len()),
            ),
            (AN_EMPTY_HEADER, found.is_some_and(|found| found.comma == 0)),
            (
                A_LATER_COMMA,
                found.is_some_and(|found| Some(found.comma) != first_comma),
            ),
            (
                THE_EXTENSION_IN_THE_HEADER,
                found.is_some_and(header_extension),
            ),
            (A_NEWLINE, text.contains('\n')),
            (A_MULTI_BYTE_CHARACTER, !text.is_ascii()),
        ])
    }
}

fn entered(states: &[(&str, bool)]) -> Vec<String> {
    states
        .iter()
        .filter(|(_, entered)| *entered)
        .map(|(state, _)| state.to_string())
        .collect()
}

/// Texts near a data URI: a scheme, header parts, the extension in half of
/// them, the comma in most of them, and data parts. Arbitrary strings are the
/// rest.
fn texts() -> impl Strategy<Value = String> {
    let schemes = prop_oneof![
        6 => Just("data:"),
        1 => select(vec!["Data:", "data", "http:"]),
    ];
    let headers = vec(select(HEADER_PARTS), 0..=6).prop_map(|parts| parts.concat());
    let extensions = select(vec!["", ";base64"]);
    let commas = prop_oneof![4 => Just(","), 1 => Just("")];
    let data_part = prop_oneof![
        select(DATA_PARTS).prop_map(str::to_string),
        vec(any::<u8>(), 0..=6).prop_map(|bytes| base64(&bytes)),
    ];
    let data = vec(data_part, 0..=3).prop_map(|parts| parts.concat());
    let near = (schemes, headers, extensions, commas, data).prop_map(
        |(scheme, header, extension, comma, data)| {
            format!("{scheme}{header}{extension}{comma}{data}")
        },
    );

    prop_oneof![
        8 => near,
        1 => vec(any::<char>(), 0..16).prop_map(String::from_iter),
    ]
}

/// Up to six bytes of the base as hex digits, which hold no delimiter of the pattern.
fn word(base: &str) -> String {
    let mut text = String::new();
    for &byte in base.as_bytes().iter().take(6) {
        text.push(char::from(LOWER_HEX[usize::from(byte >> 4)]));
        text.push(char::from(LOWER_HEX[usize::from(byte & 15)]));
    }

    text
}

/// Strict base64 of up to nine bytes of the base, in whole groups of three
/// when `whole` is set, so that no `=` ends it.
fn base64_of(base: &str, whole: bool) -> String {
    let bytes = &base.as_bytes()[..base.len().min(9)];
    let length = match whole {
        true => bytes.len() / 3 * 3,
        false => bytes.len(),
    };

    base64(&bytes[..length])
}

oracle_property!(
    data_uri_validity,
    Property {
        id: "data-uri-validity",
        law: Law {
            statement: "For every string, is_valid_data_uri is true exactly when the protocol's DataUri.valid? accepts it: the Ruby pattern `\\Adata:(?<mediatype>(?<mimetype>.+?/.+?)?(?<parameters>(?:;.+?=.+?)*))?(?<extension>;base64)?,(?<data>.*)`, in which `.` matches no newline, has a match, and when its first match in backtracking order holds `;base64`, the data of that match is strict base64, so that encode(decode(data)) == data",
            authority: "https://docs.ethscriptions.com/overview/protocol-specification, section How to validate a dataURI: \"Any method functionally equivalent to this Ruby class will work\", the class DataUri with its REGEXP and valid_base64_content?, and \"encode(decode(b64_string)) == b64_string must be true\"; https://docs.ruby-lang.org/en/master/Regexp.html: `/./` \"Matches any character except a newline\", and \"In lazy matching, the minimum number of occurrences are matched\"; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: is_valid_data_uri is true exactly when the protocol's rule accepts the string",
            limits: "the removal of null bytes when the page reads calldata as UTF-8 is not part of this function, so `\\0` is a character like any other; generated texts of at most 6 header parts and 3 data parts, and arbitrary strings of at most 16 characters",
        },
        owns: &["src/validate.rs#is_valid_data_uri"],
        oracle: Validity,
        histories: Histories::generated(texts())
            .fixed_seeds(&[1, 2])
            .state(NOT_A_DATA_URI)
            .state(NO_MATCH)
            .state(A_TEXT_MATCH)
            .state(STRICT_BASE64)
            .state(LENIENT_BASE64)
            .state(NO_BASE64_DATA)
            .state(AN_EMPTY_HEADER)
            .state(A_LATER_COMMA)
            .state(THE_EXTENSION_IN_THE_HEADER)
            .state(A_NEWLINE)
            .state(A_MULTI_BYTE_CHARACTER)
            .constructed("an upper-case scheme", &[NOT_A_DATA_URI], |base| {
                format!("DATA:,{}", word(base))
            })
            .constructed("a type without a slash", &[NO_MATCH], |base| {
                format!("data:x{},{}", word(base), word(base))
            })
            .constructed("a comma after a newline", &[NO_MATCH, A_NEWLINE], |base| {
                format!("data:text/plain\n,{}", word(base))
            })
            .constructed("a parameter without a value", &[A_TEXT_MATCH], |base| {
                format!("data:text/plain;x{},{}", word(base), word(base))
            })
            .constructed("an empty header", &[AN_EMPTY_HEADER, A_TEXT_MATCH], |base| {
                format!("data:,{}", word(base))
            })
            .constructed(
                "the extension in a parameter",
                &[A_TEXT_MATCH, THE_EXTENSION_IN_THE_HEADER, A_LATER_COMMA],
                |base| format!("data:;base64,{}x=y,{}", word(base), word(base)),
            )
            .constructed(
                "the extension in the subtype",
                &[A_TEXT_MATCH, THE_EXTENSION_IN_THE_HEADER],
                |base| format!("data:a/;base64,!{}", word(base)),
            )
            .constructed(
                "a slash after a parameter",
                &[A_TEXT_MATCH, THE_EXTENSION_IN_THE_HEADER],
                |base| format!("data:;x{}=/;base64,!{}", word(base), word(base)),
            )
            .constructed("strict base64 of the base", &[STRICT_BASE64], |base| {
                format!("data:image/png;base64,{}", base64_of(base, false))
            })
            .constructed("no base64 data", &[STRICT_BASE64, NO_BASE64_DATA], |base| {
                format!("data:text/x{};base64,", word(base))
            })
            .constructed("lenient base64", &[LENIENT_BASE64], |base| {
                format!("data:;base64,{}bD5=", base64_of(base, true))
            })
            .constructed("base64 cut by a newline", &[STRICT_BASE64, A_NEWLINE], |base| {
                format!("data:;base64,{}\n!{}", base64_of(base, false), word(base))
            })
            .constructed(
                "a comma in a parameter value",
                &[LENIENT_BASE64, A_LATER_COMMA],
                |base| format!("data:;a=,{};base64,!", word(base)),
            )
            .constructed("a comma in the data after the extension", &[LENIENT_BASE64], |base| {
                format!("data:a/b;base64,!{},c", word(base))
            })
            .constructed(
                "a multi-byte character in the type",
                &[A_MULTI_BYTE_CHARACTER, A_TEXT_MATCH],
                |base| format!("data:té/{}x,€{}", word(base), word(base)),
            ),
        work: None,
    }
    .calibrate_trace(
        "a parameter that must hold =",
        PROTOCOL_RULE,
        HistoryRef::Constructed("a parameter without a value"),
        |trace, _| trace.replace("valid", false),
    )
    .calibrate_trace(
        "lenient base64 accepted",
        PROTOCOL_RULE,
        HistoryRef::Constructed("lenient base64"),
        |trace, _| trace.replace("valid", true),
    )
    .calibrate_trace(
        "the first comma ends the header",
        PROTOCOL_RULE,
        HistoryRef::Constructed("a comma in a parameter value"),
        |trace, _| trace.replace("valid", true),
    )
    .calibrate_trace(
        "base64 read past the newline",
        PROTOCOL_RULE,
        HistoryRef::Constructed("base64 cut by a newline"),
        |trace, _| trace.replace("valid", false),
    )
    .calibrate_trace(
        "the extension before a parameter",
        PROTOCOL_RULE,
        HistoryRef::Constructed("the extension in a parameter"),
        |trace, _| trace.replace("valid", false),
    )
    .calibrate_trace(
        "the parameters before a mimetype",
        PROTOCOL_RULE,
        HistoryRef::Constructed("a slash after a parameter"),
        |trace, _| trace.replace("valid", false),
    )
    .calibrate_trace(
        "the longest subtype",
        PROTOCOL_RULE,
        HistoryRef::Constructed("a comma in the data after the extension"),
        |trace, _| trace.replace("valid", true),
    )
);
