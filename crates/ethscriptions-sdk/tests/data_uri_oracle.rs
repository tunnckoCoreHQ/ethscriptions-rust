//! This oracle owns the string that `build_data_uri_with_type` writes, and what
//! `parse_data_uri` reads from a string: the bytes and the content type, or an
//! error. It owns those two functions in `src/encode.rs` and the helpers they
//! reach.
//!
//! ```text
//! build_data_uri_with_type(b"hello world!", "text/plain", &options) // "data:text/plain,hello%20world%21"
//! build_data_uri_with_type(&[0x89, b'P'], "image/png", &options)    // "data:image/png;base64,iVA="
//! parse_data_uri(&built)               // Ok((the same bytes, the content type of the header))
//! parse_data_uri("data:;rule=esip6,a") // Ok((b"a", "text/plain;rule=esip6"))
//! parse_data_uri("data:,%e2%82%AC")    // Ok((the bytes E2 82 AC, "text/plain;charset=US-ASCII"))
//! parse_data_uri("data:,50%€")         // Ok((b"50%€", ..)), and no panic
//! parse_data_uri("data:,100% sure")    // Ok((b"100% sure", ..)), because "% " is not an escape
//! parse_data_uri("data:,%+1")          // Ok((b"%+1", ..)), because "+1" is not two hex digits
//! parse_data_uri("data:foo,x")         // Err(..), because the protocol rejects a type without "/"
//! ```
//!
//! The string `data:,hello%20world%21` reads back as `hello world!`, so what
//! does `data:,50%€` give? The two bytes after the `%` are the first two of the
//! three bytes of `€`. A parser that cuts the text at that place panics, and a
//! parser that gives the two characters to an integer parser reads `%+1` as
//! the byte 1.
//!
//! Four parts decide the result. The header is `data:`, the content type
//! unless `skip_content_type` is set, then `;rule=esip6` when `esip6` is set.
//! The form follows the content type: the text form is `,` and the escaped
//! bytes, and the base64 form is `;base64,` and the base64 of the bytes. An
//! escape is `%` and two hex digits, and it stands for one byte. The protocol
//! rule is the pattern of the class `DataUri` in the protocol specification,
//! and strict base64 after `;base64`, as `tests/data_uri_validity_oracle.rs`
//! states it.
//!
//! Built form. For every byte string, content type, and option set, the built
//! string is the header and then the form of the content type: the text form
//! for a `text/` type, `application/json`, and `image/svg+xml`, and the base64
//! form with `=` padding for every other type. In the text form only the ASCII
//! letters, the digits, `-`, `.`, `_`, and `~` stay as they are, and every
//! other byte is an escape with upper-case hex digits. The strings in
//! `tests/payload.rs` state the header and the two forms. Decision by Charlike
//! Mike Reagent (GitHub tunnckoCore), 2026-12-09: only ASCII letters, digits,
//! `-`, `.`, `_`, and `~` stay as they are, and an escape has two upper-case
//! hex digits. The SHA-256 of this string identifies the ethscription, so one
//! changed character makes another ethscription.
//!
//! Round trip. For every built string, `parse_data_uri` returns the same bytes
//! and the content type of the header: the header itself when it starts with
//! the content type, `text/plain` and then the header when it starts with `;`,
//! and `text/plain;charset=US-ASCII` when it is empty. So a header with the
//! rule and no type gives `text/plain;rule=esip6`. Decision by Charlike Mike
//! Reagent (GitHub tunnckoCore), 2026-12-09: a header with parameters and no
//! type gives text/plain and those parameters, as the data: URL processor of
//! the WHATWG Fetch standard does. A caller that breaks this law stores or
//! shows other content than the content that was inscribed.
//!
//! Parse returns. For every string, `parse_data_uri` returns `Ok` or `Err` and
//! does not panic. The function reads content that other people inscribed, so
//! a panic stops the caller on text that the caller does not control.
//!
//! Protocol rule. For every string that the protocol rule rejects,
//! `parse_data_uri` returns an error. The protocol specification says that a
//! transaction creates an ethscription when its input "is a valid data URI".
//! Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09:
//! parse_data_uri returns an error for every string that the protocol's data
//! URI rule rejects. A caller that breaks this law shows content for
//! `data:foo,x` or `data:;a=,b;base64,!`, and no ethscription holds it.
//!
//! Escapes. For every string in the text form that the protocol rule accepts,
//! each `%` with two hex digits after it, in either letter case, is that
//! byte, and every other byte is itself, also a `%` without two hex digits
//! after it. A space, a `+`, and a comma after the first comma are
//! themselves. The URL Standard of WHATWG, section "Percent-encoded bytes",
//! decodes the same way: "if byte is 0x25 (%) and the next two bytes after
//! byte in input are not in the ranges 0x30 (0) to 0x39 (9), 0x41 (A) to 0x46
//! (F), and 0x61 (a) to 0x66 (f), all inclusive, append byte to output".
//! Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: a panic
//! is a bug, a sign that is read as a hex digit is a bug, and content such as
//! `data:,100% sure`, which the protocol accepts, must be readable.
//!
//! The model reads only the history. It writes the header, then the form with
//! an escape table and a base64 writer of its own, it reads an escape with a
//! digit table of its own, and it decides the protocol rule with the matcher
//! of `tests/protocol/mod.rs`, which the validity oracle checks against
//! `is_valid_data_uri`. The first property generates byte strings, content
//! types, and options, and its constructed histories hold every byte value,
//! an empty payload, each option, and each base64 padding. The second
//! property generates strings in the text form from parts, so the payload is
//! known without a parse, and also base64 strings and arbitrary strings. Its
//! constructed histories put a `%` before a multi-byte character, before a
//! sign, and at the end, and they reach a type without `/`, a newline in the
//! header, and `;base64` after a comma in a parameter value. The driver
//! records the built string and what `parse_data_uri` returns or the message
//! of its panic. The check compares the built string and the parse result
//! exactly.
//!
//! The oracle does not establish the following. A content type with a
//! parameter, a comma, or the ending `;base64` is not generated, because no
//! rule says if `application/json;charset=utf-8` takes the text form. Build
//! writes one header that starts with `;`, which is `;rule=esip6`, so the
//! round trip checks the `text/plain` rule on that header only. The content
//! type that `build_data_uri` detects has no law here. For a string that
//! build did not write, the oracle predicts the bytes of the text form
//! only: the content type, the bytes of a base64 payload, and the text of an
//! error have no law. A string that the protocol rule accepts and that is not
//! in the text form has no law beyond a return: the protocol reads
//! `data:;base64,x=y,z` as the parameter `;base64,x=y` and the data `z`, and
//! `parse_data_uri` reads `x=y,z` as base64 and returns an error. Generated
//! byte strings hold at most 64 bytes, and generated payloads at most 16
//! parts.

mod protocol;

use ethscriptions_sdk::encode::{DataUriOptions, build_data_uri_with_type, parse_data_uri};
use orckales_core::proptest::collection::vec;
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::serde::Serialize;
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, caught, differs,
    oracle_property,
};
use protocol::{Matcher, accepts, base64, line};

const BUILT_FORM: &str = "built form";
const ROUND_TRIP: &str = "round trip";
const PARSE_RETURNS: &str = "parse returns";
const PROTOCOL_RULE: &str = "protocol rule";
const ESCAPES: &str = "escapes";

const TEXT_FORM: &str = "text form";
const BASE64_FORM: &str = "base64 form";
const EVERY_BYTE_VALUE: &str = "every byte value";
const EMPTY_PAYLOAD: &str = "an empty payload";
const SKIPPED_TYPE: &str = "a skipped content type";
const ESIP6_RULE: &str = "the esip6 rule";
const ONE_PAD: &str = "base64 with one pad";
const TWO_PADS: &str = "base64 with two pads";

const A_DECODED_ESCAPE: &str = "a decoded escape";
const A_BROKEN_ESCAPE: &str = "a broken escape";
const A_CUT_ESCAPE: &str = "an escape cut by the end";
const NON_ASCII_AFTER_PERCENT: &str = "a non-ASCII byte after a percent";
const A_SIGN_AFTER_PERCENT: &str = "a sign after a percent";
const BASE64_STRING: &str = "a base64 string";
const NOT_A_DATA_URI: &str = "no data prefix";
const NO_COMMA: &str = "no comma";
const NO_PROTOCOL_MATCH: &str = "a comma and no match of the protocol pattern";
const LENIENT_BASE64: &str = "lenient base64 in the protocol match";

/// RFC 2397, section 2: the content type of a data URI that names none.
const DEFAULT_TYPE: &str = "text/plain;charset=US-ASCII";

/// The bytes that the decision keeps as they are. They are the unreserved
/// characters of RFC 3986, section 2.3.
const UNRESERVED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
const UPPER_HEX: &[u8; 16] = b"0123456789ABCDEF";

/// One call of `build_data_uri_with_type`, and then `parse_data_uri` of its result.
#[derive(Clone, Debug)]
struct Built {
    bytes: Vec<u8>,
    content_type: String,
    skip_content_type: bool,
    esip6: bool,
}

struct Owed {
    uri: String,
    parsed: (Vec<u8>, String),
}

struct Build;

impl Oracle for Build {
    type History = Built;
    type Expected = Owed;

    /// Built form: the header, then the form of the content type. Round trip:
    /// the bytes of the history, and the content type of the header.
    fn model(&self, built: &Built, _trace: &Trace) -> Owed {
        let written = written_type(built);
        let form = match is_text(&built.content_type) {
            true => format!(",{}", escape(&built.bytes)),
            false => format!(";base64,{}", base64(&built.bytes)),
        };

        Owed {
            uri: format!("data:{written}{form}"),
            parsed: (built.bytes.clone(), returned_type(built)),
        }
    }

    /// A panic of either call cuts the trace, and then the check finds no
    /// observation where a law owes one.
    fn driver(&self, built: &Built, observe: &mut Observer) {
        let options = DataUriOptions {
            skip_content_type: built.skip_content_type,
            esip6: built.esip6,
        };
        let uri = build_data_uri_with_type(&built.bytes, &built.content_type, &options);
        observe.observe("uri", &uri);

        let parsed = parse_data_uri(&uri).map_err(|error| error.to_string());
        observe.observe("parsed", parsed);
    }

    fn check(&self, _built: &Built, trace: &Trace, owed: &Owed) -> Verdict {
        differs("uri", BUILT_FORM, trace.first("uri"), Some(&owed.uri)).and(|| {
            let parsed = Ok::<_, String>(&owed.parsed);
            differs("parsed", ROUND_TRIP, trace.first("parsed"), Some(parsed))
        })
    }

    fn reached(&self, built: &Built, _trace: &Trace, _owed: &Owed) -> Vec<String> {
        let text = is_text(&built.content_type);
        let length = built.bytes.len();

        entered(&[
            (TEXT_FORM, text),
            (BASE64_FORM, !text),
            (
                EVERY_BYTE_VALUE,
                every_byte().iter().all(|byte| built.bytes.contains(byte)),
            ),
            (EMPTY_PAYLOAD, built.bytes.is_empty()),
            (SKIPPED_TYPE, built.skip_content_type),
            (ESIP6_RULE, built.esip6),
            (ONE_PAD, !text && length % 3 == 2),
            (TWO_PADS, !text && length % 3 == 1),
        ])
    }
}

/// What the header holds after `data:`: the content type unless it is skipped,
/// then the rule when it is set.
fn written_type(built: &Built) -> String {
    let content_type = match built.skip_content_type {
        true => "",
        false => built.content_type.as_str(),
    };
    let rule = match built.esip6 {
        true => ";rule=esip6",
        false => "",
    };

    format!("{content_type}{rule}")
}

/// Round trip: the content type of the header. A header that starts with `;`
/// holds parameters and no type, so `text/plain` comes before it.
fn returned_type(built: &Built) -> String {
    let written = written_type(built);
    if written.is_empty() {
        return DEFAULT_TYPE.to_string();
    }
    if written.starts_with(';') {
        return format!("text/plain{written}");
    }

    written
}

/// The content types of the text form: a `text/` type, `application/json`, and `image/svg+xml`.
fn is_text(content_type: &str) -> bool {
    content_type.starts_with("text/")
        || ["application/json", "image/svg+xml"].contains(&content_type)
}

fn escape(bytes: &[u8]) -> String {
    let mut text = String::new();
    for &byte in bytes {
        if UNRESERVED.contains(&byte) {
            text.push(char::from(byte));
            continue;
        }

        text.push('%');
        text.push(char::from(UPPER_HEX[usize::from(byte >> 4)]));
        text.push(char::from(UPPER_HEX[usize::from(byte & 15)]));
    }

    text
}

fn every_byte() -> Vec<u8> {
    (0..=u8::MAX).collect()
}

fn entered(states: &[(&str, bool)]) -> Vec<String> {
    states
        .iter()
        .filter(|(_, entered)| *entered)
        .map(|(state, _)| state.to_string())
        .collect()
}

/// Byte strings of at most 64 bytes, half of them printable ASCII, so that a
/// text payload holds both kept bytes and escaped bytes.
fn byte_strings() -> impl Strategy<Value = Vec<u8>> {
    vec(prop_oneof![any::<u8>(), 0x20_u8..0x7f], 0..=64)
}

/// A type and a subtype, with no parameter. The list holds the three rules of
/// the text form and a neighbor of each that takes the base64 form.
fn content_types() -> impl Strategy<Value = String> {
    let known = select(vec![
        "text/plain",
        "text/html",
        "application/json",
        "image/svg+xml",
        "image/png",
        "application/octet-stream",
        "application/json5",
        "image/svg",
        "texts/plain",
        "application/text",
    ]);

    prop_oneof![
        known.prop_map(str::to_string),
        "text/[a-z0-9.+-]{1,10}",
        "[a-z]{1,6}/[a-z0-9.+-]{1,10}",
    ]
}

fn builds() -> impl Strategy<Value = Built> {
    (
        byte_strings(),
        content_types(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(bytes, content_type, skip_content_type, esip6)| Built {
            bytes,
            content_type,
            skip_content_type,
            esip6,
        })
}

fn with_every_byte(base: &Built, content_type: &str) -> Built {
    Built {
        bytes: [base.bytes.clone(), every_byte()].concat(),
        content_type: content_type.to_string(),
        ..base.clone()
    }
}

/// The base in the base64 form, with `past` bytes after its last whole group of three.
fn past_a_group(base: &Built, past: usize) -> Built {
    let whole = base.bytes.len() / 3 * 3;
    let bytes = base.bytes[..whole]
        .iter()
        .copied()
        .chain(every_byte())
        .take(whole + past);

    Built {
        bytes: bytes.collect(),
        content_type: "application/octet-stream".to_string(),
        ..base.clone()
    }
}

fn replace_uri(trace: &Trace, from: &str, to: &str) -> Option<Trace> {
    let uri = trace.first("uri")?.as_str()?;
    trace.replace("uri", uri.replace(from, to))
}

oracle_property!(
    data_uri_build,
    Property {
        id: "data-uri-build",
        law: Law {
            statement: "For every byte string, content type, and option set, build_data_uri_with_type returns `data:`, the content type unless it is skipped, `;rule=esip6` when it is set, and then `,` and the escaped bytes for a `text/` type, `application/json`, and `image/svg+xml`, or `;base64,` and the padded base64 of the bytes for every other type; only ASCII letters, digits, `-`, `.`, `_`, and `~` stay as they are, and every other byte is `%` and two upper-case hex digits. parse_data_uri of that string returns the same bytes and the content type of its header: the header when it starts with the content type, `text/plain` and then the header when it starts with `;`, and `text/plain;charset=US-ASCII` when it is empty",
            authority: "tests/payload.rs, the tests parse_reverses_build_for_text to parse_defaults_the_content_type_when_build_skips_it and prepare_applies_esip6_and_skip_content_type; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: only ASCII letters, digits, `-`, `.`, `_`, and `~` stay as they are, and an escape has two upper-case hex digits; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: a header with parameters and no type gives text/plain and those parameters, as the data: URL processor of the WHATWG Fetch standard does",
            limits: "content types of a type and a subtype, with no parameter, no comma, and no `;base64` ending; the only header that starts with `;` is `;rule=esip6`, the one such header that build writes; generated byte strings of at most 64 bytes and constructed ones of at most 320; it says nothing about the content type that build_data_uri detects",
        },
        owns: &[
            "src/encode.rs#build_data_uri_with_type",
            "src/encode.rs#parse_data_uri",
        ],
        oracle: Build,
        histories: Histories::generated(builds())
            .fixed_seeds(&[1, 2])
            .state(TEXT_FORM)
            .state(BASE64_FORM)
            .state(EVERY_BYTE_VALUE)
            .state(EMPTY_PAYLOAD)
            .state(SKIPPED_TYPE)
            .state(ESIP6_RULE)
            .state(ONE_PAD)
            .state(TWO_PADS)
            .constructed("every byte value as text", &[EVERY_BYTE_VALUE, TEXT_FORM], |base| {
                with_every_byte(base, "text/plain")
            })
            .constructed("every byte value in base64", &[EVERY_BYTE_VALUE, BASE64_FORM], |base| {
                with_every_byte(base, "application/octet-stream")
            })
            .constructed("no bytes", &[EMPTY_PAYLOAD], |base| Built {
                bytes: Vec::new(),
                ..base.clone()
            })
            .constructed("no content type", &[SKIPPED_TYPE], |base| Built {
                skip_content_type: true,
                esip6: false,
                ..base.clone()
            })
            .constructed("the rule after the content type", &[ESIP6_RULE], |base| Built {
                skip_content_type: false,
                esip6: true,
                ..base.clone()
            })
            .constructed("the rule and no content type", &[ESIP6_RULE, SKIPPED_TYPE], |base| Built {
                skip_content_type: true,
                esip6: true,
                ..base.clone()
            })
            .constructed("two bytes past a group", &[ONE_PAD], |base| past_a_group(base, 2))
            .constructed("one byte past a group", &[TWO_PADS], |base| past_a_group(base, 1)),
        work: None,
    }
    .calibrate_trace(
        "an escape in lower case",
        BUILT_FORM,
        HistoryRef::Constructed("every byte value as text"),
        |trace, _| replace_uri(trace, "%2F", "%2f"),
    )
    .calibrate_trace(
        "a space written as a plus",
        BUILT_FORM,
        HistoryRef::Constructed("every byte value as text"),
        |trace, _| replace_uri(trace, "%20", "+"),
    )
    .calibrate_trace(
        "base64 without padding",
        BUILT_FORM,
        HistoryRef::Constructed("one byte past a group"),
        |trace, _| replace_uri(trace, "=", ""),
    )
    .calibrate_trace(
        "the rule before the content type",
        BUILT_FORM,
        HistoryRef::Constructed("the rule after the content type"),
        |trace, built| {
            let swapped = format!("data:;rule=esip6{}", built.content_type);
            replace_uri(trace, &format!("data:{};rule=esip6", built.content_type), &swapped)
        },
    )
    .calibrate_trace(
        "bytes read as text",
        ROUND_TRIP,
        HistoryRef::Constructed("every byte value as text"),
        |trace, built| {
            let lossy = String::from_utf8_lossy(&built.bytes).into_owned().into_bytes();
            trace.replace("parsed", Ok::<_, String>((lossy, returned_type(built))))
        },
    )
    .calibrate_trace(
        "the rule lost from the content type",
        ROUND_TRIP,
        HistoryRef::Constructed("the rule after the content type"),
        |trace, built| {
            let parsed = (built.bytes.clone(), built.content_type.clone());
            trace.replace("parsed", Ok::<_, String>(parsed))
        },
    )
    .calibrate_trace(
        "the default type for a header with the rule only",
        ROUND_TRIP,
        HistoryRef::Constructed("the rule and no content type"),
        |trace, built| {
            let parsed = (built.bytes.clone(), DEFAULT_TYPE.to_string());
            trace.replace("parsed", Ok::<_, String>(parsed))
        },
    )
    .calibrate_trace(
        "the header with the rule only as the content type",
        ROUND_TRIP,
        HistoryRef::Constructed("the rule and no content type"),
        |trace, built| {
            let parsed = (built.bytes.clone(), ";rule=esip6".to_string());
            trace.replace("parsed", Ok::<_, String>(parsed))
        },
    )
);

/// A string for `parse_data_uri`. `payload` is set when the grammar wrote the
/// string in the text form, as `data:`, a media type, a comma, and this payload.
#[derive(Clone, Debug)]
struct Input {
    uri: String,
    payload: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(crate = "orckales_core::serde")]
enum Payload {
    Bytes(Vec<u8>),
    Error,
}

/// What the laws owe for one string, beyond a return without a panic.
enum Due {
    /// Protocol rule: an error, because the protocol rule rejects the string.
    Rejected,
    /// Escapes: the payload of a string in the text form that the protocol
    /// rule accepts, read as bytes, or an error.
    Payload(Payload),
    /// No more: the protocol rule accepts the string, and it is in another form.
    Returns,
}

struct Parse;

impl Oracle for Parse {
    type History = Input;
    type Expected = Due;

    /// Protocol rule first, because the escapes owe bytes only for a string
    /// that the protocol rule accepts.
    fn model(&self, input: &Input, _trace: &Trace) -> Due {
        if !accepts(&input.uri) {
            return Due::Rejected;
        }

        match input.payload.as_deref() {
            Some(payload) => Due::Payload(unescape(payload)),
            None => Due::Returns,
        }
    }

    fn driver(&self, input: &Input, observe: &mut Observer) {
        match caught(|| parse_data_uri(&input.uri)) {
            Ok(Ok((bytes, _))) => observe.observe("payload", Payload::Bytes(bytes)),
            Ok(Err(_)) => observe.observe("payload", Payload::Error),
            Err(panic) => observe.observe("panic", panic),
        }
    }

    fn check(&self, _input: &Input, trace: &Trace, due: &Due) -> Verdict {
        let payload = trace.first("payload");

        differs("panic", PARSE_RETURNS, trace.first("panic"), None::<&str>).and(|| match due {
            Due::Rejected => differs("payload", PROTOCOL_RULE, payload, Some(&Payload::Error)),
            Due::Payload(owed) => differs("payload", ESCAPES, payload, Some(owed)),
            Due::Returns => Verdict::Pass,
        })
    }

    fn reached(&self, input: &Input, _trace: &Trace, due: &Due) -> Vec<String> {
        let after: Vec<&[u8]> = input
            .payload
            .iter()
            .flat_map(|text| after_percents(text))
            .collect();
        let decoded = matches!(due, Due::Payload(Payload::Bytes(_)));
        let data_prefix = input.uri.starts_with("data:");
        let found = line(&input.uri).and_then(Matcher::first_match);
        let rejected = matches!(due, Due::Rejected);
        let signed = |after: &&[u8]| matches!(after, [b'+', digit] if digit.is_ascii_hexdigit());

        entered(&[
            (A_DECODED_ESCAPE, decoded && !after.is_empty()),
            (
                A_BROKEN_ESCAPE,
                matches!(due, Due::Payload(_)) && after.iter().any(bare_percent),
            ),
            (A_CUT_ESCAPE, after.iter().any(|after| after.len() < 2)),
            (
                NON_ASCII_AFTER_PERCENT,
                after.iter().any(|after| !after.is_ascii()),
            ),
            (A_SIGN_AFTER_PERCENT, after.iter().any(signed)),
            (
                BASE64_STRING,
                input.payload.is_none() && input.uri.contains(";base64,"),
            ),
            (NOT_A_DATA_URI, !data_prefix),
            (NO_COMMA, data_prefix && !input.uri.contains(',')),
            (
                NO_PROTOCOL_MATCH,
                data_prefix && input.uri.contains(',') && found.is_none(),
            ),
            (
                LENIENT_BASE64,
                rejected && found.is_some_and(|found| found.extension),
            ),
        ])
    }
}

/// Escapes: `%` and two hex digits are one byte, and every other byte is
/// itself, a `%` without two hex digits after it included.
fn unescape(payload: &str) -> Payload {
    let mut bytes = Vec::new();
    let mut rest = payload.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        let digits = rest
            .split_first_chunk::<2>()
            .and_then(|([high, low], after)| Some((hex_digit(*high)?, hex_digit(*low)?, after)));
        match (byte, digits) {
            (b'%', Some((high, low, after))) => {
                bytes.push(high * 16 + low);
                rest = after;
            }
            _ => bytes.push(byte),
        }
    }

    Payload::Bytes(bytes)
}

/// A `%` that two hex digits do not follow.
fn bare_percent(after: &&[u8]) -> bool {
    !matches!(after, [high, low] if high.is_ascii_hexdigit() && low.is_ascii_hexdigit())
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// The bytes after each `%` of a payload, two of them or the ones that are left.
fn after_percents(payload: &str) -> impl Iterator<Item = &[u8]> {
    let bytes = payload.as_bytes();
    payload
        .match_indices('%')
        .map(move |(index, _)| &bytes[index + 1..bytes.len().min(index + 3)])
}

fn text_form(media_type: &str, payload: &str) -> Input {
    Input {
        uri: format!("data:{media_type},{payload}"),
        payload: Some(payload.to_string()),
    }
}

fn other_form(uri: String) -> Input {
    Input { uri, payload: None }
}

/// A payload that holds valid escapes only: the escaped bytes of the base.
fn clean(base: &Input) -> String {
    escape(base.uri.as_bytes())
}

/// Media types as a caller can write them. None holds a comma, and none ends
/// in `;base64`, because the generated class holds no digit.
fn media_types() -> impl Strategy<Value = String> {
    let known = select(vec![
        "",
        "text/plain",
        "text/plain;charset=utf-8",
        "application/json",
        ";rule=esip6",
        "image/png",
    ]);

    prop_oneof![known.prop_map(str::to_string), "[a-z/;=+.-]{0,12}"]
}

/// Payloads of valid escapes and plain characters, payloads with a `%` in
/// every position around a digit, a sign, and a multi-byte character, and
/// payloads of any characters, control characters and line breaks included.
fn payloads() -> impl Strategy<Value = String> {
    prop_oneof![
        "(%[0-9a-fA-F]{2}|[+,;= ~.0-9a-zA-Zé€😀-]){0,16}",
        "(%[0-9a-fA-F]{2}|%[+-][0-9a-f]|[%+,;= ~.0-9a-fA-FgzZé€😀-]){0,16}",
        vec(any::<char>(), 0..12).prop_map(String::from_iter),
    ]
}

fn inputs() -> impl Strategy<Value = Input> {
    prop_oneof![
        5 => (media_types(), payloads()).prop_map(|(media_type, payload)| text_form(&media_type, &payload)),
        1 => (media_types(), payloads())
            .prop_map(|(media_type, data)| other_form(format!("data:{media_type};base64,{data}"))),
        1 => payloads().prop_map(|rest| other_form(format!("data:{}", rest.replace(',', ";")))),
        1 => payloads().prop_map(|rest| other_form(format!("http:{rest}"))),
    ]
}

oracle_property!(
    data_uri_parse,
    Property {
        id: "data-uri-parse",
        law: Law {
            statement: "For every string, parse_data_uri returns Ok or Err and does not panic. For every string that the protocol's data URI rule rejects, it returns Err. For every string that is `data:`, a media type with no comma and no `;base64` ending, a comma, and a payload, where the protocol's rule accepts the string, the bytes are the payload with each `%` and two hex digits read as that byte and every other byte as itself, a `%` without two hex digits after it included",
            authority: "the Result signature of parse_data_uri in src/encode.rs; tests/payload.rs, the tests parse_reverses_build_for_text and parse_keeps_a_percent_without_two_hex_digits; the URL Standard of WHATWG, section 1.3 Percent-encoded bytes; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: a panic is a bug, a sign that is read as a hex digit is a bug, and content such as data:,100% sure, which the protocol accepts, must be readable; https://docs.ethscriptions.com/overview/protocol-specification, section How to validate a dataURI, the class DataUri, as tests/data_uri_validity_oracle.rs states it; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: parse_data_uri returns an error for every string that the protocol's data URI rule rejects",
            limits: "payloads of at most 16 generated parts; it says nothing about the text of an error, about the content type, or about the bytes of a string with `;base64`; a string that the protocol's rule accepts and that is not in the text form has no law beyond a return, such as `data:;base64,x=y,z`, which the protocol accepts and parse_data_uri rejects",
        },
        owns: &["src/encode.rs#parse_data_uri"],
        oracle: Parse,
        histories: Histories::generated(inputs())
            .fixed_seeds(&[1, 2])
            .state(A_DECODED_ESCAPE)
            .state(A_BROKEN_ESCAPE)
            .state(A_CUT_ESCAPE)
            .state(NON_ASCII_AFTER_PERCENT)
            .state(A_SIGN_AFTER_PERCENT)
            .state(BASE64_STRING)
            .state(NOT_A_DATA_URI)
            .state(NO_COMMA)
            .state(NO_PROTOCOL_MATCH)
            .state(LENIENT_BASE64)
            .constructed("an escape in each letter case", &[A_DECODED_ESCAPE], |base| {
                text_form("text/plain", &format!("{}%e2%82%AC", clean(base)))
            })
            .constructed("two letters that are not hex digits", &[A_BROKEN_ESCAPE], |base| {
                text_form("", &format!("{}%zz{}", clean(base), clean(base)))
            })
            .constructed("one digit and the end", &[A_CUT_ESCAPE, A_BROKEN_ESCAPE], |base| {
                text_form("", &format!("{}%4", clean(base)))
            })
            .constructed("a percent at the end", &[A_CUT_ESCAPE, A_BROKEN_ESCAPE], |base| {
                text_form("text/plain", &format!("{}%", clean(base)))
            })
            .constructed(
                "a percent before a multi-byte character",
                &[NON_ASCII_AFTER_PERCENT, A_BROKEN_ESCAPE],
                |base| text_form("", &format!("{}50%€", clean(base))),
            )
            .constructed(
                "a percent, a space, and a multi-byte character",
                &[NON_ASCII_AFTER_PERCENT, A_BROKEN_ESCAPE],
                |base| text_form("text/plain", &format!("{}100% étoile", clean(base))),
            )
            .constructed(
                "a plus and a digit after a percent",
                &[A_SIGN_AFTER_PERCENT, A_BROKEN_ESCAPE],
                |base| text_form("", &format!("{}%+7", clean(base))),
            )
            .constructed("base64 of any text", &[BASE64_STRING], |base| {
                other_form(format!("data:text/plain;base64,{}", base.uri))
            })
            .constructed("another scheme", &[NOT_A_DATA_URI], |base| {
                other_form(format!("http:{}", base.uri))
            })
            .constructed("a media type and no payload", &[NO_COMMA], |base| {
                other_form(format!("data:{}", base.uri.replace(',', ";")))
            })
            .constructed("a type without a slash", &[NO_PROTOCOL_MATCH], |base| {
                text_form("foo", &clean(base))
            })
            .constructed("a newline in the header", &[NO_PROTOCOL_MATCH], |base| {
                other_form(format!("data:text/plain\n;base64,{}", base64(base.uri.as_bytes())))
            })
            .constructed("a comma in a parameter value", &[LENIENT_BASE64], |base| {
                text_form(";a=", &format!("{};base64,!", clean(base)))
            }),
        work: None,
    }
    .calibrate_driver(
        "the panic at a multi-byte character",
        PARSE_RETURNS,
        HistoryRef::Constructed("a percent before a multi-byte character"),
        |_, observe| observe.observe("panic", "byte index 3 is not a char boundary"),
    )
    .calibrate_trace(
        "the bytes of a type without a slash",
        PROTOCOL_RULE,
        HistoryRef::Constructed("a type without a slash"),
        |trace, input| trace.replace("payload", unescape(input.payload.as_deref()?)),
    )
    .calibrate_trace(
        "the payload after the first comma",
        PROTOCOL_RULE,
        HistoryRef::Constructed("a comma in a parameter value"),
        |trace, input| trace.replace("payload", unescape(input.payload.as_deref()?)),
    )
    .calibrate_trace(
        "a sign read as a hex digit",
        ESCAPES,
        HistoryRef::Constructed("a plus and a digit after a percent"),
        |trace, input| {
            let clean = input.payload.as_deref()?.strip_suffix("%+7")?;
            let Payload::Bytes(mut bytes) = unescape(clean) else {
                return None;
            };
            bytes.push(7);
            trace.replace("payload", Payload::Bytes(bytes))
        },
    )
    .calibrate_trace(
        "an escape left as it is written",
        ESCAPES,
        HistoryRef::Constructed("an escape in each letter case"),
        |trace, input| {
            let written = input.payload.as_deref()?.as_bytes().to_vec();
            trace.replace("payload", Payload::Bytes(written))
        },
    )
    .calibrate_trace(
        "a percent before a space as an error",
        ESCAPES,
        HistoryRef::Constructed("a percent, a space, and a multi-byte character"),
        |trace, _| trace.replace("payload", Payload::Error),
    )
    .calibrate_trace(
        "a percent at the end dropped",
        ESCAPES,
        HistoryRef::Constructed("a percent at the end"),
        |trace, input| {
            let clean = input.payload.as_deref()?.strip_suffix('%')?;
            trace.replace("payload", unescape(clean))
        },
    )
);
