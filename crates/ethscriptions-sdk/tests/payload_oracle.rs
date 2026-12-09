//! This oracle owns what `prepare_payload` returns for one input and one set
//! of options: the data URI, its SHA-256, the preview, and the calldata that
//! an inscription sends. It also owns the data URI of `build_data_uri`. It
//! owns those two functions in `src/encode.rs` and the helpers they reach.
//!
//! ```text
//! prepare_payload(b"hello", &options)
//!     // data_uri "data:text/plain,hello", sha of that text, size 5, calldata the same text
//! prepare_payload(br#"{"a":1}"#, &options)
//!     // content_type "application/json", data_uri "data:application/json,%7B%22a%22%3A1%7D"
//! prepare_payload(file, &PrepareInscribeOptions { gzip: true, source: InputSource::File, ..options })
//!     // the same data_uri and sha as without gzip; calldata starts with 1F 8B and unzips to data_uri
//! prepare_payload(literal, &PrepareInscribeOptions { gzip: true, ..options })
//!     // calldata is the data URI, because gzip applies to file and stdin input only
//! prepare_payload(b"hello world", &PrepareInscribeOptions { data_uri_limit: 10, ..options })
//!     // data_uri_truncated "data:text/...", and data_uri is whole
//! ```
//!
//! Without gzip, the calldata of `hello` is `data:text/plain,hello`. So what
//! is the calldata with gzip? One answer puts the gzip bytes inside the data
//! URI: `data:text/plain,%1F%8B%08..`. An indexer reads that calldata as text,
//! and the ethscription then holds gzip bytes with another SHA. ESIP-7 has the
//! other answer: the calldata is the gzip of the whole data URI.
//!
//! Three parts decide the result. The data URI is the built form of the input
//! bytes, with the content type of their class. The calldata is the bytes
//! that the transaction sends. The reading is what an indexer gets from the
//! calldata by ESIP-7: calldata that starts with `1F 8B` is unzipped, and it
//! is invalid when its content is more than 10 times its size.
//!
//! Identity. For every input and option set, `data_uri` is the built form of
//! the input bytes with the content type of the input: `application/json` for
//! a JSON object or array, `image/svg+xml` for text that starts with `<svg`,
//! `text/plain` for other text, `image/png` for bytes with the PNG signature,
//! and `application/octet-stream` for other bytes. `sha` is the SHA-256 of
//! `data_uri`, `size` is the count of input bytes, and `build_data_uri`
//! returns the same string. Gzip and the preview limit change none of them.
//! The tests in `tests/payload.rs` state each of these.
//!
//! Preview. For every input and limit, `data_uri_truncated` is the first
//! `data_uri_limit` characters of `data_uri`, and then `...` when it left
//! characters out. `tests/payload.rs` states it.
//!
//! Calldata. For every input and option set, an indexer reads `data_uri` from
//! the calldata. With `gzip` set and input from a file or stdin, the calldata
//! is gzip data that starts with `1F 8B`, and `gzipped_size` is its size.
//! With no gzip, or with literal input, the calldata is the bytes of
//! `data_uri`, and `gzipped_size` is `None`. When gzip makes calldata that
//! ESIP-7 rejects, `prepare_payload` returns an error and no calldata. ESIP-7,
//! Specification, states the form and the limit. Decision by Charlike Mike
//! Reagent (GitHub tunnckoCore), 2026-12-09: gzip bytes inside the data URI
//! are not intended.
//!
//! The model reads only the history. The grammar writes each input as one
//! class of content, so the content type is known without detection. The
//! model writes the built form with an escape table and a base64 writer of
//! its own, and it takes the SHA-256 from the `sha2` crate, the library that
//! production uses. The exact gzip bytes are the choice of the compressor, so
//! the driver records the reading of the calldata, with the `flate2` decoder
//! in the place of the indexer, and the check compares the reading with the
//! data URI.
//!
//! The oracle does not establish the following. A refusal is accepted for
//! every gzipped data URI of more than 200 bytes, because only the compressor
//! decides the size, and a smaller data URI cannot pass the limit of ESIP-7.
//! `optimize` is set only for content that is not an image, so the conversion
//! of PNG and JPEG input has no law here. Text that is one JSON number,
//! string, or literal, and text that starts with `<?xml`, are not generated,
//! because no rule decides their content type. Generated inputs hold at most
//! 64 bytes.

use std::io::Read;

use ethscriptions_sdk::encode::{
    DataUriOptions, InputSource, PrepareInscribeOptions, build_data_uri, prepare_payload,
};
use flate2::read::GzDecoder;
use orckales_core::proptest::collection::vec;
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::serde::Serialize;
use orckales_core::serde_json::{Value, json};
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, differs,
    oracle_property, violation,
};
use sha2::{Digest, Sha256};

const IDENTITY: &str = "identity";
const PREVIEW: &str = "preview";
const CALLDATA: &str = "calldata";

const JSON_INPUT: &str = "a JSON document";
const SVG_INPUT: &str = "an SVG text";
const TEXT_INPUT: &str = "plain text";
const PNG_INPUT: &str = "bytes with the PNG signature";
const OTHER_BYTES: &str = "other bytes";
const NO_INPUT: &str = "no input bytes";
const GZIP_OF_A_FILE: &str = "gzip of file or stdin input";
const GZIP_OF_A_LITERAL: &str = "gzip asked for literal input";
const NO_GZIP: &str = "no gzip";
const A_LONG_RUN: &str = "gzip of a long run of one byte";
const A_CUT_PREVIEW: &str = "a cut preview";
const A_WHOLE_PREVIEW: &str = "a whole preview";
const A_LIMIT_AT_THE_END: &str = "a limit at the end of the data URI";
const OPTIMIZE: &str = "optimize for content that is not an image";

/// The signature and the first chunk name of a PNG file, as in `tests/payload.rs`.
const PNG_SIGNATURE: [u8; 16] = [
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R',
];
/// ESIP-7: the first two bytes of gzipped calldata.
const GZIP_MAGIC: [u8; 2] = [0x1F, 0x8B];
/// ESIP-7: calldata is invalid when its content is more than 10 times its size.
const MAX_RATIO: usize = 10;
/// A gzip file has 18 bytes of header and trailer and 2 bytes or more of
/// data. So a data URI of at most 200 bytes is never more than 10 times its
/// gzip.
const NEVER_PAST_THE_RATIO: usize = 200;

const UNRESERVED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
const UPPER_HEX: &[u8; 16] = b"0123456789ABCDEF";
const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// One call of `prepare_payload`. `content_type` is the type of the class of
/// content that the grammar wrote into `bytes`.
#[derive(Clone, Debug)]
struct Payload {
    bytes: Vec<u8>,
    content_type: &'static str,
    source: InputSource,
    optimize: bool,
    gzip: bool,
    esip6: bool,
    skip_content_type: bool,
    data_uri_limit: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(crate = "orckales_core::serde")]
enum Prepared {
    Ready {
        content_type: String,
        data_uri: String,
        sha: String,
        size: usize,
    },
    Refused,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(crate = "orckales_core::serde")]
enum GzippedSize {
    None,
    OfTheCalldata,
    Another,
}

/// The calldata as the law sees it: if it is gzip data, what an indexer reads
/// from it, and what `gzipped_size` says about it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(crate = "orckales_core::serde")]
struct Sent {
    gzipped: bool,
    reading: Option<String>,
    gzipped_size: GzippedSize,
}

struct Owed {
    ready: Prepared,
    data_uri: String,
    preview: String,
    sent: Sent,
    may_refuse: bool,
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

fn lower_hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for &byte in bytes {
        text.push(char::from(LOWER_HEX[usize::from(byte >> 4)]));
        text.push(char::from(LOWER_HEX[usize::from(byte & 15)]));
    }

    text
}

/// The built form of the data URI codec: the header, then the text form for
/// a `text/` type, `application/json`, and `image/svg+xml`, and the base64
/// form for every other type.
fn built_form(payload: &Payload) -> String {
    let content_type = match payload.skip_content_type {
        true => "",
        false => payload.content_type,
    };
    let rule = match payload.esip6 {
        true => ";rule=esip6",
        false => "",
    };
    let text = payload.content_type.starts_with("text/")
        || ["application/json", "image/svg+xml"].contains(&payload.content_type);

    match text {
        true => format!("data:{content_type}{rule},{}", escape(&payload.bytes)),
        false => format!(
            "data:{content_type}{rule};base64,{}",
            base64(&payload.bytes)
        ),
    }
}

/// Preview: the first `limit` characters, and `...` when some are left out.
fn preview(data_uri: &str, limit: usize) -> String {
    let kept: String = data_uri.chars().take(limit).collect();
    if kept.len() == data_uri.len() {
        return kept;
    }

    format!("{kept}...")
}

fn gzipped(payload: &Payload) -> bool {
    payload.gzip && payload.source != InputSource::Literal
}

/// Identity, preview, and calldata of one history.
fn owed(payload: &Payload) -> Owed {
    let data_uri = built_form(payload);
    let gzipped = gzipped(payload);
    let gzipped_size = match gzipped {
        true => GzippedSize::OfTheCalldata,
        false => GzippedSize::None,
    };

    Owed {
        ready: Prepared::Ready {
            content_type: payload.content_type.to_string(),
            sha: lower_hex(&Sha256::digest(data_uri.as_bytes())),
            size: payload.bytes.len(),
            data_uri: data_uri.clone(),
        },
        preview: preview(&data_uri, payload.data_uri_limit),
        sent: Sent {
            gzipped,
            reading: Some(data_uri.clone()),
            gzipped_size,
        },
        may_refuse: gzipped && data_uri.len() > NEVER_PAST_THE_RATIO,
        data_uri,
    }
}

/// ESIP-7: what an indexer reads from calldata. Calldata that starts with the
/// gzip magic is unzipped, and it is invalid when it does not unzip, or when
/// its content is more than 10 times its size.
fn reading(calldata: &[u8]) -> Option<String> {
    if !calldata.starts_with(&GZIP_MAGIC) {
        return String::from_utf8(calldata.to_vec()).ok();
    }

    let mut content = Vec::new();
    GzDecoder::new(calldata).read_to_end(&mut content).ok()?;
    if content.len() > MAX_RATIO * calldata.len() {
        return None;
    }

    String::from_utf8(content).ok()
}

struct Prepare;

impl Oracle for Prepare {
    type History = Payload;
    type Expected = Owed;

    fn model(&self, payload: &Payload, _trace: &Trace) -> Owed {
        owed(payload)
    }

    /// The driver reads the calldata as an indexer does, and records the
    /// reading. It does not record the gzip bytes, which no law fixes.
    fn driver(&self, payload: &Payload, observe: &mut Observer) {
        let uri_options = DataUriOptions {
            skip_content_type: payload.skip_content_type,
            esip6: payload.esip6,
        };
        observe.observe("uri", build_data_uri(&payload.bytes, &uri_options));

        let options = PrepareInscribeOptions {
            source: payload.source,
            optimize: payload.optimize,
            gzip: payload.gzip,
            esip6: payload.esip6,
            skip_content_type: payload.skip_content_type,
            data_uri_limit: payload.data_uri_limit,
        };
        let Ok(prepared) = prepare_payload(&payload.bytes, &options) else {
            observe.observe("prepared", Prepared::Refused);
            return;
        };

        let calldata = prepared.calldata;
        let gzipped_size = match prepared.gzipped_size {
            None => GzippedSize::None,
            Some(size) if size == calldata.len() => GzippedSize::OfTheCalldata,
            Some(_) => GzippedSize::Another,
        };
        observe.observe(
            "prepared",
            Prepared::Ready {
                content_type: prepared.content_type,
                data_uri: prepared.data_uri,
                sha: prepared.sha,
                size: prepared.size,
            },
        );
        observe.observe("preview", prepared.data_uri_truncated);
        observe.observe(
            "sent",
            Sent {
                gzipped: calldata.starts_with(&GZIP_MAGIC),
                reading: reading(&calldata),
                gzipped_size,
            },
        );
    }

    fn check(&self, _payload: &Payload, trace: &Trace, owed: &Owed) -> Verdict {
        differs("uri", IDENTITY, trace.first("uri"), Some(&owed.data_uri)).and(|| {
            let refused = trace.first("prepared") == Some(&json!("Refused"));
            if refused && owed.may_refuse {
                return Verdict::Pass;
            }
            if refused {
                let difference = "prepare_payload refused a payload whose calldata ESIP-7 accepts";
                return violation("prepared", CALLDATA, difference);
            }

            differs(
                "prepared",
                IDENTITY,
                trace.first("prepared"),
                Some(&owed.ready),
            )
            .and(|| {
                differs(
                    "preview",
                    PREVIEW,
                    trace.first("preview"),
                    Some(&owed.preview),
                )
            })
            .and(|| differs("sent", CALLDATA, trace.first("sent"), Some(&owed.sent)))
        })
    }

    fn reached(&self, payload: &Payload, _trace: &Trace, owed: &Owed) -> Vec<String> {
        let length = owed.data_uri.len();
        let gzipped = gzipped(payload);
        let run = payload.bytes.len() >= 1024
            && payload.bytes.iter().all(|byte| *byte == payload.bytes[0]);

        entered(&[
            (JSON_INPUT, payload.content_type == "application/json"),
            (SVG_INPUT, payload.content_type == "image/svg+xml"),
            (TEXT_INPUT, payload.content_type == "text/plain"),
            (PNG_INPUT, payload.content_type == "image/png"),
            (
                OTHER_BYTES,
                payload.content_type == "application/octet-stream",
            ),
            (NO_INPUT, payload.bytes.is_empty()),
            (GZIP_OF_A_FILE, gzipped),
            (GZIP_OF_A_LITERAL, payload.gzip && !gzipped),
            (NO_GZIP, !payload.gzip),
            (A_LONG_RUN, gzipped && run),
            (A_CUT_PREVIEW, payload.data_uri_limit < length),
            (A_WHOLE_PREVIEW, payload.data_uri_limit > length),
            (A_LIMIT_AT_THE_END, payload.data_uri_limit == length),
            (OPTIMIZE, payload.optimize),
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

/// A JSON object or array of up to three small values, in the compact form
/// or with line breaks.
fn json_documents() -> impl Strategy<Value = Vec<u8>> {
    let leaf = prop_oneof![
        any::<i32>().prop_map(|number| json!(number)),
        "[a-z é€]{0,6}".prop_map(|text| json!(text)),
        any::<bool>().prop_map(|flag| json!(flag)),
        Just(Value::Null),
    ];
    let object = vec(("[a-z]{1,4}", leaf.clone()), 0..=3)
        .prop_map(|fields| Value::Object(fields.into_iter().collect()));
    let array = vec(leaf, 0..=3).prop_map(Value::Array);

    (prop_oneof![object, array], any::<bool>()).prop_map(|(document, pretty)| {
        let text = match pretty {
            true => format!("{document:#}"),
            false => document.to_string(),
        };
        text.into_bytes()
    })
}

/// Text that starts with `<svg`, after spaces or a line break in some histories.
fn svg_texts() -> impl Strategy<Value = Vec<u8>> {
    (select(vec!["", " ", "\n  "]), "[a-z0-9 =\"/<>é]{0,24}")
        .prop_map(|(before, rest)| format!("{before}<svg{rest}").into_bytes())
}

/// Text that is no JSON document and no SVG: its first character starts
/// neither, and the rest is any characters. The empty text is one of them.
fn plain_texts() -> impl Strategy<Value = Vec<u8>> {
    let rest = prop_oneof![
        "[a-zA-Z0-9 %+,;é€😀]{0,24}",
        vec(any::<char>(), 0..12).prop_map(String::from_iter),
    ];
    let text = ("[a-eg-mo-su-zA-Z_!(*é€]", rest).prop_map(|(first, rest)| format!("{first}{rest}"));

    prop_oneof![9 => text, 1 => Just(String::new())].prop_map(String::into_bytes)
}

fn png_bytes() -> impl Strategy<Value = Vec<u8>> {
    vec(any::<u8>(), 0..=32).prop_map(|rest| [PNG_SIGNATURE.as_slice(), &rest].concat())
}

/// Bytes that are not UTF-8 and start as no known file does: the byte values
/// 0 to 11, as the test of every byte value in `tests/payload.rs` starts, then
/// up to 40 bytes, then `FF`.
fn other_bytes() -> impl Strategy<Value = Vec<u8>> {
    vec(any::<u8>(), 0..=40).prop_map(|rest| {
        let start: Vec<u8> = (0..12).collect();
        [start.as_slice(), &rest, &[0xFF]].concat()
    })
}

fn contents() -> impl Strategy<Value = (Vec<u8>, &'static str)> {
    prop_oneof![
        json_documents().prop_map(|bytes| (bytes, "application/json")),
        svg_texts().prop_map(|bytes| (bytes, "image/svg+xml")),
        plain_texts().prop_map(|bytes| (bytes, "text/plain")),
        png_bytes().prop_map(|bytes| (bytes, "image/png")),
        other_bytes().prop_map(|bytes| (bytes, "application/octet-stream")),
    ]
}

/// Every option set, with `optimize` only for content that is not an image.
fn payloads() -> impl Strategy<Value = Payload> {
    let sources = select(vec![
        InputSource::Literal,
        InputSource::File,
        InputSource::Stdin,
    ]);
    let limits = prop_oneof![0_usize..=60, Just(500_usize)];
    let flags = (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>());

    (contents(), sources, flags, limits).prop_map(
        |((bytes, content_type), source, (optimize, gzip, esip6, skip_content_type), limit)| {
            Payload {
                bytes,
                content_type,
                source,
                optimize: optimize && content_type != "image/png",
                gzip,
                esip6,
                skip_content_type,
                data_uri_limit: limit,
            }
        },
    )
}

fn of_class(base: &Payload, bytes: &[u8], content_type: &'static str) -> Payload {
    Payload {
        bytes: bytes.to_vec(),
        content_type,
        optimize: false,
        ..base.clone()
    }
}

fn gzip_of(base: &Payload, source: InputSource) -> Payload {
    Payload {
        gzip: true,
        source,
        ..base.clone()
    }
}

fn with_limit(base: &Payload, change: impl Fn(usize) -> usize) -> Payload {
    Payload {
        data_uri_limit: change(built_form(base).len()),
        ..base.clone()
    }
}

fn change_sent(trace: &Trace, payload: &Payload, edit: impl FnOnce(&mut Sent)) -> Option<Trace> {
    let mut sent = owed(payload).sent;
    edit(&mut sent);
    trace.replace("sent", sent)
}

fn change_ready(
    trace: &Trace,
    payload: &Payload,
    edit: impl FnOnce(&mut String, &mut String, &mut String, &mut usize),
) -> Option<Trace> {
    let Prepared::Ready {
        mut content_type,
        mut data_uri,
        mut sha,
        mut size,
    } = owed(payload).ready
    else {
        return None;
    };
    edit(&mut content_type, &mut data_uri, &mut sha, &mut size);

    trace.replace(
        "prepared",
        Prepared::Ready {
            content_type,
            data_uri,
            sha,
            size,
        },
    )
}

oracle_property!(
    payload_prepare,
    Property {
        id: "payload-prepare",
        law: Law {
            statement: "For every input and option set, prepare_payload returns as data_uri the built form of the input bytes with the content type of the input: application/json for a JSON object or array, image/svg+xml for text that starts with `<svg`, text/plain for other text, image/png for bytes with the PNG signature, and application/octet-stream for other bytes; sha is the SHA-256 of data_uri, size is the count of input bytes, and build_data_uri returns the same string. data_uri_truncated is the first data_uri_limit characters of data_uri, and then `...` when it left characters out. An indexer reads data_uri from the calldata: with gzip set and input from a file or stdin, the calldata is gzip data that starts with 1F 8B and gzipped_size is its size; otherwise the calldata is the bytes of data_uri and gzipped_size is None. When gzip makes calldata that ESIP-7 rejects, prepare_payload returns an error",
            authority: "tests/payload.rs, the tests prepare_builds_and_hashes_the_data_uri to prepare_keeps_non_image_input_when_optimizing and parse_reverses_build_for_text to parse_reverses_build_for_every_byte_value; ESIP-7, Specification: gzipped calldata has the leading bytes 0x1F8B, is unzipped and then processed normally, and is valid only with a compression ratio of 10 or less; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: gzip bytes inside the data URI are not intended",
            limits: "a refusal is accepted for every gzipped data URI of more than 200 bytes; optimize only for content that is not an image, so the conversion of PNG and JPEG input has no law; no text of one JSON number, string, or literal, and no text that starts with `<?xml`; generated inputs of at most 64 bytes and constructed ones of at most 4,160",
        },
        owns: &[
            "src/encode.rs#prepare_payload",
            "src/encode.rs#build_data_uri",
        ],
        oracle: Prepare,
        histories: Histories::generated(payloads())
            .fixed_seeds(&[1, 2])
            .state(JSON_INPUT)
            .state(SVG_INPUT)
            .state(TEXT_INPUT)
            .state(PNG_INPUT)
            .state(OTHER_BYTES)
            .state(NO_INPUT)
            .state(GZIP_OF_A_FILE)
            .state(GZIP_OF_A_LITERAL)
            .state(NO_GZIP)
            .state(A_LONG_RUN)
            .state(A_CUT_PREVIEW)
            .state(A_WHOLE_PREVIEW)
            .state(A_LIMIT_AT_THE_END)
            .state(OPTIMIZE)
            .constructed("a JSON object", &[JSON_INPUT], |base| {
                of_class(base, br#"{"name":"test","list":[1,2,3]}"#, "application/json")
            })
            .constructed("an SVG after a line break", &[SVG_INPUT], |base| {
                let svg = b"\n<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
                of_class(base, svg, "image/svg+xml")
            })
            .constructed("text with a percent and a multi-byte character", &[TEXT_INPUT], |base| {
                of_class(base, "hello 100% \u{e9}toile".as_bytes(), "text/plain")
            })
            .constructed("the PNG signature alone", &[PNG_INPUT], |base| {
                of_class(base, &PNG_SIGNATURE, "image/png")
            })
            .constructed("every byte value", &[OTHER_BYTES], |base| {
                let every: Vec<u8> = (0..=u8::MAX).collect();
                of_class(base, &every, "application/octet-stream")
            })
            .constructed("no bytes", &[NO_INPUT, TEXT_INPUT], |base| {
                of_class(base, b"", "text/plain")
            })
            .constructed("gzip of a file", &[GZIP_OF_A_FILE], |base| {
                gzip_of(base, InputSource::File)
            })
            .constructed("gzip of stdin", &[GZIP_OF_A_FILE], |base| {
                gzip_of(base, InputSource::Stdin)
            })
            .constructed("gzip of a repeated word from a file", &[GZIP_OF_A_FILE, TEXT_INPUT], |base| {
                let words = b"hello hello hello hello hello";
                gzip_of(&of_class(base, words, "text/plain"), InputSource::File)
            })
            .constructed("gzip of a literal", &[GZIP_OF_A_LITERAL], |base| {
                gzip_of(base, InputSource::Literal)
            })
            .constructed("a file without gzip", &[NO_GZIP], |base| Payload {
                gzip: false,
                source: InputSource::File,
                ..base.clone()
            })
            .constructed("gzip of 4,096 equal bytes", &[A_LONG_RUN, GZIP_OF_A_FILE], |base| {
                let byte = b'a' + base.bytes.first().copied().unwrap_or(0) % 26;
                let run = of_class(base, &[byte; 4096], "text/plain");
                gzip_of(&run, InputSource::File)
            })
            .constructed("a preview that is one character short", &[A_CUT_PREVIEW], |base| {
                with_limit(base, |length| length - 1)
            })
            .constructed("a preview of no characters", &[A_CUT_PREVIEW], |base| {
                with_limit(base, |_| 0)
            })
            .constructed("a limit one past the end", &[A_WHOLE_PREVIEW], |base| {
                with_limit(base, |length| length + 1)
            })
            .constructed("a limit at the end", &[A_LIMIT_AT_THE_END], |base| {
                with_limit(base, |length| length)
            })
            .constructed("optimize for a JSON object", &[OPTIMIZE, JSON_INPUT], |base| Payload {
                optimize: true,
                ..of_class(base, br#"{"a":1}"#, "application/json")
            }),
        work: None,
    }
    .calibrate_trace(
        "calldata without gzip for a file",
        CALLDATA,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, payload| {
            change_sent(trace, payload, |sent| {
                sent.gzipped = false;
                sent.gzipped_size = GzippedSize::None;
            })
        },
    )
    .calibrate_trace(
        "gzip bytes inside the data URI",
        CALLDATA,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, payload| {
            change_sent(trace, payload, |sent| {
                sent.gzipped = false;
                sent.reading = Some("data:text/plain,%1F%8B%08%00".to_string());
            })
        },
    )
    .calibrate_trace(
        "calldata that an indexer rejects",
        CALLDATA,
        HistoryRef::Constructed("gzip of a file"),
        |trace, payload| change_sent(trace, payload, |sent| sent.reading = None),
    )
    .calibrate_trace(
        "the size of the input as the gzipped size",
        CALLDATA,
        HistoryRef::Constructed("gzip of stdin"),
        |trace, payload| {
            change_sent(trace, payload, |sent| sent.gzipped_size = GzippedSize::Another)
        },
    )
    .calibrate_trace(
        "gzip of literal input",
        CALLDATA,
        HistoryRef::Constructed("gzip of a literal"),
        |trace, payload| {
            change_sent(trace, payload, |sent| {
                sent.gzipped = true;
                sent.gzipped_size = GzippedSize::OfTheCalldata;
            })
        },
    )
    .calibrate_trace(
        "a refusal of a small payload",
        CALLDATA,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, _| trace.replace("prepared", Prepared::Refused),
    )
    .with_difference("refused a payload whose calldata ESIP-7 accepts")
    .calibrate_trace(
        "the digest of the gzip bytes",
        IDENTITY,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, payload| {
            change_ready(trace, payload, |_, data_uri, sha, _| {
                *data_uri = "data:text/plain,%1F%8B%08%00".to_string();
                *sha = lower_hex(&Sha256::digest(data_uri.as_bytes()));
            })
        },
    )
    .calibrate_trace(
        "the size of the data URI as the size",
        IDENTITY,
        HistoryRef::Constructed("a JSON object"),
        |trace, payload| {
            change_ready(trace, payload, |_, data_uri, _, size| *size = data_uri.len())
        },
    )
    .calibrate_trace(
        "a JSON object as plain text",
        IDENTITY,
        HistoryRef::Constructed("a JSON object"),
        |trace, payload| {
            change_ready(trace, payload, |content_type, _, _, _| {
                *content_type = "text/plain".to_string();
            })
        },
    )
    .calibrate_trace(
        "a cut preview without the dots",
        PREVIEW,
        HistoryRef::Constructed("a preview that is one character short"),
        |trace, payload| {
            let preview = owed(payload).preview;
            trace.replace("preview", preview.trim_end_matches('.').to_string())
        },
    )
    .calibrate_trace(
        "dots after a whole preview",
        PREVIEW,
        HistoryRef::Constructed("a limit at the end"),
        |trace, payload| trace.replace("preview", format!("{}...", owed(payload).preview)),
    )
);
