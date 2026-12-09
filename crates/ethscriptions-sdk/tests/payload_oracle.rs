//! This oracle owns what `prepare_payload` returns for one input and one set
//! of options: the data URI, its SHA-256, the WebP of `optimize`, the
//! preview, and the calldata that an inscription sends. It also owns the data
//! URI of `build_data_uri`. It owns those two functions in `src/encode.rs`
//! and the helpers they reach.
//!
//! ```text
//! prepare_payload(b"hello", &options)
//!     // data_uri "data:text/plain,hello", sha of that text, size 5, calldata the same text
//! build_data_uri(b"<?xml version=\"1.0\"?><note/>", &options)
//!     // "data:text/plain,%3C%3Fxml...", because XML with no <svg start tag is no SVG image
//! prepare_payload(file, &PrepareInscribeOptions { gzip: true, source: InputSource::File, ..options })
//!     // the same data_uri and sha as without gzip; calldata the gzip of data_uri when it is smaller
//!     // calldata the bytes of data_uri when its gzip is not smaller, as for "hello"
//!     // an error when data_uri is more than 10 times the size of that gzip
//! prepare_payload(literal, &PrepareInscribeOptions { gzip: true, ..options })
//!     // calldata is the data URI, because gzip applies to file and stdin input only
//! prepare_payload(png, &PrepareInscribeOptions { optimize: true, ..options })
//!     // content_type "image/webp", data_uri a WebP image of the same width and height
//!     // an error when the bytes do not decode, or decode wider or taller than 16,383 pixels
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
//! bytes with the content type of their class, or with `optimize`, the built
//! form of the WebP image that a PNG or JPEG input decodes to. The calldata
//! is the bytes that the transaction sends. The ratio is the size of the data
//! URI over the size of its gzip: by ESIP-7, an indexer unzips calldata that
//! starts with `1F 8B`, and rejects it when its content is more than 10 times
//! its size.
//!
//! Identity. For every input and option set, `build_data_uri` returns the
//! built form of the input bytes with the content type of the input:
//! `application/json` for a JSON text, which is one object, array, number,
//! string, `true`, `false`, or `null` with optional white space around it;
//! `image/svg+xml` for other text whose trimmed form starts with `<svg`, or
//! starts with `<?xml` and has an `<svg` start tag, the text `<svg`, after
//! it; `text/plain` for other text, so XML with no `<svg` start tag is plain
//! text; `image/png` for bytes with the PNG signature, `image/jpeg` for bytes
//! with the JPEG signature, and `application/octet-stream` for other bytes.
//! Without a WebP conversion, `prepare_payload` returns that content type and
//! data URI. `sha` is the SHA-256 of `data_uri`, and `size` is the count of
//! input bytes. Gzip and the preview limit change none of them. The tests in
//! `tests/payload.rs` state each of these, RFC 2046, section 4.2, names
//! `image/jpeg`, and RFC 8259, section 2, says "A JSON text is a serialized
//! value". Decision by Charlike Mike Reagent (GitHub tunnckoCore),
//! 2026-12-09: text is image/svg+xml only when it is an SVG document; other
//! XML is plain text.
//!
//! WebP. For every PNG or JPEG input with `optimize` set, input that decodes
//! as an image gives `content_type` `image/webp` and as `data_uri` the built
//! form of a WebP image with the same width and height. Input that does not
//! decode, or decodes as an image wider or taller than the 16,383 pixels that
//! WebP holds, gives an error and no panic. `optimize` keeps other content as
//! it is. The tests `prepare_converts_png_to_webp_when_optimizing` and
//! `prepare_keeps_non_image_input_when_optimizing` state the conversion.
//! Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: with
//! optimize, PNG or JPEG input that does not decode as an image is refused.
//! Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: with
//! optimize, an image that WebP cannot hold, wider or taller than 16,383
//! pixels, is refused.
//!
//! Preview. For every input and limit, `data_uri_truncated` is the first
//! `data_uri_limit` characters of `data_uri`, and then `...` when it left
//! characters out. `tests/payload.rs` states it.
//!
//! Calldata. With `gzip` set and input from a file or stdin,
//! `prepare_payload` returns an error exactly when `data_uri` is more than 10
//! times the size of its gzip, so at exactly 10 times the gzip is the
//! calldata. Otherwise the calldata is the gzip of `data_uri` and
//! `gzipped_size` is its size when the gzip is smaller than `data_uri`, and
//! the bytes of `data_uri` with `gzipped_size` `None` when it is not. With no
//! gzip, or with literal input, the calldata is the bytes of `data_uri`, and
//! `gzipped_size` is `None`. ESIP-7, Specification, states the form and the
//! ratio. Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09:
//! gzip bytes inside the data URI are not intended, and gzip that makes the
//! calldata larger is a bug. A short data URI such as `data:text/plain,hello`
//! has a gzip of about twice its size, because a gzip file has 18 bytes of
//! header and trailer.
//!
//! The model reads only the history. The grammar writes each input as one
//! class of content, and an image file with its width and height, so the
//! content type and the image are known without detection. Text after
//! `<?xml` ends in an `<svg` start tag, or holds no `s` after the
//! declaration, so no `<svg` either. The model writes
//! the built form with an escape table and a base64 writer of its own. It
//! takes the SHA-256 from the `sha2` crate and the gzip from the `flate2`
//! encoder at its default level, the libraries that production uses, so the
//! oracle tests neither the digest nor the compressor. The WebP bytes are the
//! choice of the encoder, so the check accepts any data URI with the WebP
//! header whose base64 text the `webp` decoder reads as an image of that
//! width and height, and then owes the digest, the preview, and the calldata
//! of that data URI. The driver records a panic of `prepare_payload` in the
//! place of its result. Runs of one letter put the data URI at exactly 10
//! times the size of its gzip, and at one byte more. Lines of 16,383 and
//! 16,384 pixels put an image at the side of WebP, and one pixel past it.
//!
//! The oracle does not establish the following. Generated image files hold at
//! most 8 by 8 pixels, as the `image` encoders write them: PNG in gray, gray
//! and alpha, RGB, and RGBA of 8 or 16 bits, and JPEG in 8-bit gray and RGB.
//! So no palette, interlaced, animated, progressive, or CMYK file is
//! generated. Images past 8 by 8 pixels are the constructed lines of 16,383 and
//! 16,384 pixels by 1 in 8-bit RGB, so no image of more than 16,384 pixels a
//! side is decoded. PNG and JPEG bytes
//! that do not decode are the signature and at most 32 more bytes, fewer than
//! the smallest image file of the format. JSON numbers stay in the range of
//! `f64`, because serde_json reads no number past it, such as `1e400`, and
//! no rule decides the content type of such text. Other generated inputs
//! hold at most 100 bytes.

use std::io::{Cursor, Write};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use ethscriptions_sdk::encode::{
    DataUriOptions, InputSource, PrepareInscribeOptions, build_data_uri, prepare_payload,
};
use flate2::Compression;
use flate2::write::GzEncoder;
use image::{ColorType, DynamicImage, ImageFormat, RgbaImage};
use orckales_core::proptest::collection::vec;
use orckales_core::proptest::num;
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::serde::Serialize;
use orckales_core::serde_json::{Value, json};
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, caught, differs,
    oracle_property, violation,
};
use sha2::{Digest, Sha256};

const IDENTITY: &str = "identity";
const WEBP: &str = "webp";
const PREVIEW: &str = "preview";
const CALLDATA: &str = "calldata";

const JSON_INPUT: &str = "a JSON document";
const JSON_VALUE: &str = "one JSON number, string, or literal";
const SVG_INPUT: &str = "an SVG text";
const XML_SVG: &str = "an SVG text after an XML declaration";
const TEXT_INPUT: &str = "plain text";
const XML_TEXT: &str = "an XML text with no `<svg` start tag";
const SVG_TAG_IN_TEXT: &str = "text with an `<svg` start tag after its start";
const PNG_INPUT: &str = "bytes with the PNG signature";
const JPEG_INPUT: &str = "bytes with the JPEG signature";
const OTHER_BYTES: &str = "other bytes";
const NO_INPUT: &str = "no input bytes";
const A_KEPT_IMAGE: &str = "an image without optimize";
const GZIP_OF_A_FILE: &str = "gzip of file or stdin input";
const GZIP_OF_A_LITERAL: &str = "gzip asked for literal input";
const NO_GZIP: &str = "no gzip";
const AT_THE_RATIO: &str = "a data URI 10 times the size of its gzip";
const PAST_THE_RATIO: &str = "a data URI more than 10 times the size of its gzip";
const GZIP_NOT_SMALLER: &str = "a gzip that is not smaller than its data URI";
const A_CUT_PREVIEW: &str = "a cut preview";
const A_WHOLE_PREVIEW: &str = "a whole preview";
const A_LIMIT_AT_THE_END: &str = "a limit at the end of the data URI";
const OPTIMIZE: &str = "optimize for content that is not an image";
const A_CONVERSION: &str = "optimize for an image that decodes";
const A_GRAY_CONVERSION: &str = "optimize for a gray image";
const A_DEEP_CONVERSION: &str = "optimize for an image of 16-bit channels";
const NO_IMAGE: &str = "optimize for PNG or JPEG bytes that do not decode";
const AT_THE_WEBP_SIDE: &str = "optimize for an image 16,383 pixels wide or tall";
const PAST_THE_WEBP_SIDE: &str = "optimize for an image wider or taller than WebP holds";

/// The signature and the first chunk name of a PNG file, as in `tests/payload.rs`.
const PNG_SIGNATURE: [u8; 16] = [
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R',
];
/// The start of image marker of a JPEG file, and the first byte of the next marker.
const JPEG_SIGNATURE: [u8; 3] = [0xFF, 0xD8, 0xFF];
/// ESIP-7: calldata is invalid when its content is more than 10 times its size.
const MAX_RATIO: usize = 10;
/// Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: with
/// optimize, an image that WebP cannot hold, wider or taller than 16,383
/// pixels, is refused.
const MAX_WEBP_SIDE: u32 = 16_383;

const PNG: Format = (ImageFormat::Png, "image/png");
const JPEG: Format = (ImageFormat::Jpeg, "image/jpeg");
const PNG_LAYOUTS: [ColorType; 8] = [
    ColorType::L8,
    ColorType::La8,
    ColorType::Rgb8,
    ColorType::Rgba8,
    ColorType::L16,
    ColorType::La16,
    ColorType::Rgb16,
    ColorType::Rgba16,
];
const JPEG_LAYOUTS: [ColorType; 2] = [ColorType::L8, ColorType::Rgb8];

const UNRESERVED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
const UPPER_HEX: &[u8; 16] = b"0123456789ABCDEF";
const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// An image file format and its content type.
type Format = (ImageFormat, &'static str);

/// The image that the bytes of a file encode: its size and its pixel layout.
#[derive(Clone, Copy, Debug)]
struct Image {
    width: u32,
    height: u32,
    layout: ColorType,
}

/// One call of `prepare_payload`. `content_type` is the type of the class of
/// content that the grammar wrote into `bytes`, and `image` is the image of
/// an image file, or `None` when the bytes encode no image.
#[derive(Clone, Debug)]
struct Payload {
    bytes: Vec<u8>,
    content_type: &'static str,
    image: Option<Image>,
    source: InputSource,
    optimize: bool,
    gzip: bool,
    esip6: bool,
    skip_content_type: bool,
    data_uri_limit: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(crate = "orckales_core::serde")]
struct Ready {
    content_type: String,
    data_uri: String,
    sha: String,
    size: usize,
}

/// What `prepare_payload` did: it returned a payload or an error, or it
/// panicked with this message.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(crate = "orckales_core::serde")]
enum Prepared {
    Ready(Ready),
    Refused,
    Panicked(String),
}

/// The calldata in lower hex, and what `gzipped_size` says about it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(crate = "orckales_core::serde")]
struct Sent {
    calldata: String,
    gzipped_size: Option<usize>,
}

/// The data URI that `prepare_payload` owes before the calldata.
enum Content {
    /// The built form of the input bytes.
    Input,
    /// The built form, with `image/webp`, of a WebP image of this size.
    Webp { width: u32, height: u32 },
    /// None: the input has the type of an image, and decodes as none or as
    /// one that WebP cannot hold.
    NoWebp,
}

struct Owed {
    built: String,
    content: Content,
}

/// What `prepare_payload` owes for one data URI. `sent` is `None` when the
/// calldata law owes a refusal.
struct Promise {
    ready: Ready,
    preview: String,
    sent: Option<Sent>,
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

/// The gzip that the `flate2` encoder writes at its default level.
fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).expect("a Vec takes every write");
    encoder.finish().expect("a Vec takes every write")
}

/// The header of the built form: `data:`, then the content type unless the
/// options skip it, then the ESIP-6 rule.
fn header(payload: &Payload, content_type: &str) -> String {
    let content_type = match payload.skip_content_type {
        true => "",
        false => content_type,
    };
    let rule = match payload.esip6 {
        true => ";rule=esip6",
        false => "",
    };

    format!("data:{content_type}{rule}")
}

/// The built form of the data URI codec: the header, then the text form for
/// a `text/` type, `application/json`, and `image/svg+xml`, and the base64
/// form for every other type.
fn built_form(payload: &Payload) -> String {
    let header = header(payload, payload.content_type);
    let text = payload.content_type.starts_with("text/")
        || ["application/json", "image/svg+xml"].contains(&payload.content_type);

    match text {
        true => format!("{header},{}", escape(&payload.bytes)),
        false => format!("{header};base64,{}", base64(&payload.bytes)),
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

fn of_image_type(payload: &Payload) -> bool {
    ["image/png", "image/jpeg"].contains(&payload.content_type)
}

fn past_the_webp_side(image: &Image) -> bool {
    image.width > MAX_WEBP_SIDE || image.height > MAX_WEBP_SIDE
}

/// Identity and WebP: the data URI of one history.
fn owed(payload: &Payload) -> Owed {
    let webp_image = payload.image.filter(|image| !past_the_webp_side(image));
    let content = match (payload.optimize && of_image_type(payload), webp_image) {
        (false, _) => Content::Input,
        (true, Some(image)) => Content::Webp {
            width: image.width,
            height: image.height,
        },
        (true, None) => Content::NoWebp,
    };

    Owed {
        built: built_form(payload),
        content,
    }
}

/// Identity, preview, and calldata of one data URI. ESIP-7 rejects the gzip
/// when the data URI is more than 10 times its size, and a gzip that is not
/// smaller than the data URI is not sent.
fn promise(payload: &Payload, content_type: &str, data_uri: &str) -> Promise {
    let plain = Sent {
        calldata: lower_hex(data_uri.as_bytes()),
        gzipped_size: None,
    };
    let gzip = gzip(data_uri.as_bytes());
    let sent = match gzipped(payload) {
        false => Some(plain),
        true if data_uri.len() > MAX_RATIO * gzip.len() => None,
        true if gzip.len() >= data_uri.len() => Some(plain),
        true => Some(Sent {
            calldata: lower_hex(&gzip),
            gzipped_size: Some(gzip.len()),
        }),
    };

    Promise {
        ready: Ready {
            content_type: content_type.to_string(),
            data_uri: data_uri.to_string(),
            sha: lower_hex(&Sha256::digest(data_uri.as_bytes())),
            size: payload.bytes.len(),
        },
        preview: preview(data_uri, payload.data_uri_limit),
        sent,
    }
}

/// WebP: the observed data URI, when it is the built form with `image/webp`
/// of a WebP image of this size. The error is the difference.
fn webp_data_uri(
    payload: &Payload,
    trace: &Trace,
    width: u32,
    height: u32,
) -> Result<String, String> {
    let ready = trace
        .first("prepared")
        .and_then(|prepared| prepared.get("Ready"));
    let Some(ready) = ready else {
        return Err("prepare_payload returned no data URI for an image that decodes".to_string());
    };
    let content_type = &ready["content_type"];
    if content_type != "image/webp" {
        return Err(format!(
            "the content type is {content_type}, not image/webp"
        ));
    }

    let header = format!("{};base64,", header(payload, "image/webp"));
    let data_uri = ready["data_uri"].as_str().unwrap_or_default();
    let webp = data_uri
        .strip_prefix(&header)
        .and_then(|text| BASE64.decode(text).ok());
    let Some(webp) = webp else {
        return Err(format!("the data URI is not {header} and base64 text"));
    };
    let Some(image) = webp::Decoder::new(&webp).decode() else {
        return Err("the data URI holds no WebP image".to_string());
    };
    if (image.width(), image.height()) != (width, height) {
        let size = format!("{}x{}", image.width(), image.height());
        return Err(format!(
            "the WebP image is {size} pixels, not {width}x{height}"
        ));
    }

    Ok(data_uri.to_string())
}

/// The promise of the data URI that the laws fix, or `None` when the WebP
/// law owes a refusal. The error is a difference under the WebP law.
fn promised(payload: &Payload, trace: &Trace, owed: &Owed) -> Result<Option<Promise>, String> {
    match owed.content {
        Content::Input => Ok(Some(promise(payload, payload.content_type, &owed.built))),
        Content::Webp { width, height } => webp_data_uri(payload, trace, width, height)
            .map(|data_uri| Some(promise(payload, "image/webp", &data_uri))),
        Content::NoWebp => Ok(None),
    }
}

/// Calldata first, because it decides a refusal, then identity and preview.
fn judged(trace: &Trace, promise: &Promise) -> Verdict {
    let refused = trace.first("prepared") == Some(&json!(Prepared::Refused));
    match (&promise.sent, refused) {
        (None, true) => Verdict::Pass,
        (None, false) => {
            let difference = "prepare_payload returned calldata that ESIP-7 rejects";
            violation("prepared", CALLDATA, difference)
        }
        (Some(_), true) => {
            let difference = "prepare_payload refused a payload whose calldata ESIP-7 accepts";
            violation("prepared", CALLDATA, difference)
        }
        (Some(sent), false) => differs(
            "prepared",
            IDENTITY,
            trace.first("prepared"),
            Some(&Prepared::Ready(promise.ready.clone())),
        )
        .and(|| {
            differs(
                "preview",
                PREVIEW,
                trace.first("preview"),
                Some(&promise.preview),
            )
        })
        .and(|| differs("sent", CALLDATA, trace.first("sent"), Some(sent))),
    }
}

struct Prepare;

impl Oracle for Prepare {
    type History = Payload;
    type Expected = Owed;

    fn model(&self, payload: &Payload, _trace: &Trace) -> Owed {
        owed(payload)
    }

    /// The driver records the calldata in hex, `Refused` for an error, and
    /// `Panicked` for a panic.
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
        let prepared = match caught(|| prepare_payload(&payload.bytes, &options)) {
            Ok(Ok(prepared)) => prepared,
            Ok(Err(_)) => {
                observe.observe("prepared", Prepared::Refused);
                return;
            }
            Err(panic) => {
                observe.observe("prepared", Prepared::Panicked(panic));
                return;
            }
        };

        observe.observe(
            "prepared",
            Prepared::Ready(Ready {
                content_type: prepared.content_type,
                data_uri: prepared.data_uri,
                sha: prepared.sha,
                size: prepared.size,
            }),
        );
        observe.observe("preview", prepared.data_uri_truncated);
        observe.observe(
            "sent",
            Sent {
                calldata: lower_hex(&prepared.calldata),
                gzipped_size: prepared.gzipped_size,
            },
        );
    }

    /// The model fixes every data URI but a WebP one, which the check takes
    /// from the trace once the WebP law accepts it.
    fn check(&self, payload: &Payload, trace: &Trace, owed: &Owed) -> Verdict {
        differs("uri", IDENTITY, trace.first("uri"), Some(&owed.built)).and(|| {
            match promised(payload, trace, owed) {
                Ok(Some(promise)) => judged(trace, &promise),
                Ok(None) => differs(
                    "prepared",
                    WEBP,
                    trace.first("prepared"),
                    Some(&Prepared::Refused),
                ),
                Err(difference) => violation("prepared", WEBP, &difference),
            }
        })
    }

    fn reached(&self, payload: &Payload, _trace: &Trace, owed: &Owed) -> Vec<String> {
        let gzipped = gzipped(payload);
        let input = matches!(owed.content, Content::Input);
        let converted = matches!(owed.content, Content::Webp { .. });
        let length = owed.built.len();
        let at_the_ratio = MAX_RATIO * gzip(owed.built.as_bytes()).len();
        let optimized_image = payload.image.filter(|_| payload.optimize);
        let at_the_side = optimized_image
            .is_some_and(|image| image.width == MAX_WEBP_SIDE || image.height == MAX_WEBP_SIDE);
        let layout = payload.image.map(|image| image.layout);
        let gray = matches!(
            layout,
            Some(ColorType::L8 | ColorType::La8 | ColorType::L16 | ColorType::La16)
        );
        let deep = matches!(
            layout,
            Some(ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16)
        );
        let json = payload.content_type == "application/json";
        let svg = payload.content_type == "image/svg+xml";
        let text = payload.content_type == "text/plain";
        let trimmed = payload.bytes.trim_ascii_start();
        let container = trimmed.starts_with(b"{") || trimmed.starts_with(b"[");
        let xml = trimmed.starts_with(b"<?xml");
        let svg_tag = payload.bytes.windows(4).any(|window| window == b"<svg");

        entered(&[
            (JSON_INPUT, json),
            (JSON_VALUE, json && !container),
            (SVG_INPUT, svg),
            (XML_SVG, svg && xml),
            (TEXT_INPUT, text),
            (XML_TEXT, text && xml),
            (SVG_TAG_IN_TEXT, text && svg_tag),
            (PNG_INPUT, payload.content_type == "image/png"),
            (JPEG_INPUT, payload.content_type == "image/jpeg"),
            (
                OTHER_BYTES,
                payload.content_type == "application/octet-stream",
            ),
            (NO_INPUT, payload.bytes.is_empty()),
            (A_KEPT_IMAGE, payload.image.is_some() && !payload.optimize),
            (GZIP_OF_A_FILE, gzipped),
            (GZIP_OF_A_LITERAL, payload.gzip && !gzipped),
            (NO_GZIP, !payload.gzip),
            (AT_THE_RATIO, gzipped && input && length == at_the_ratio),
            (PAST_THE_RATIO, gzipped && input && length > at_the_ratio),
            (
                GZIP_NOT_SMALLER,
                gzipped && input && gzip(owed.built.as_bytes()).len() >= length,
            ),
            (A_CUT_PREVIEW, input && payload.data_uri_limit < length),
            (A_WHOLE_PREVIEW, input && payload.data_uri_limit > length),
            (
                A_LIMIT_AT_THE_END,
                input && payload.data_uri_limit == length,
            ),
            (OPTIMIZE, payload.optimize && !of_image_type(payload)),
            (A_CONVERSION, converted),
            (A_GRAY_CONVERSION, converted && gray),
            (A_DEEP_CONVERSION, converted && deep),
            (
                NO_IMAGE,
                payload.optimize && of_image_type(payload) && payload.image.is_none(),
            ),
            (AT_THE_WEBP_SIDE, at_the_side),
            (
                PAST_THE_WEBP_SIDE,
                optimized_image.is_some_and(|image| past_the_webp_side(&image)),
            ),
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

/// RFC 8259, section 2: a JSON text is one value with optional white space
/// around it. Here the value is a JSON object or array of up to three small
/// values, in the compact form or with line breaks, or one number, string,
/// or literal, such as a finite `f64` or a string of any characters as
/// serde_json writes it.
fn json_documents() -> impl Strategy<Value = Vec<u8>> {
    let leaf = prop_oneof![
        any::<i32>().prop_map(|number| json!(number)),
        "[a-z é€]{0,6}".prop_map(|text| json!(text)),
        any::<bool>().prop_map(|flag| json!(flag)),
        Just(Value::Null),
    ];
    let object = vec(("[a-z]{1,4}", leaf.clone()), 0..=3)
        .prop_map(|fields| Value::Object(fields.into_iter().collect()));
    let array = vec(leaf.clone(), 0..=3).prop_map(Value::Array);
    let finite = num::f64::POSITIVE
        | num::f64::NEGATIVE
        | num::f64::NORMAL
        | num::f64::SUBNORMAL
        | num::f64::ZERO;
    let value = prop_oneof![
        leaf,
        finite.prop_map(|number| json!(number)),
        vec(any::<char>(), 0..12).prop_map(|text| json!(String::from_iter(text))),
    ];
    let white_space = select(vec!["", " ", "\t", "\n", "\r"]);

    (
        white_space.clone(),
        prop_oneof![object, array, value],
        any::<bool>(),
        white_space,
    )
        .prop_map(|(before, document, pretty, after)| {
            let text = match pretty {
                true => format!("{document:#}"),
                false => document.to_string(),
            };
            format!("{before}{text}{after}").into_bytes()
        })
}

/// Text that starts with `<svg`, after spaces or a line break in some histories.
fn svg_texts() -> impl Strategy<Value = Vec<u8>> {
    (select(vec!["", " ", "\n  "]), "[a-z0-9 =\"/<>é]{0,24}")
        .prop_map(|(before, rest)| format!("{before}<svg{rest}").into_bytes())
}

/// Text that starts with `<?xml`, after spaces or a line break in some
/// histories, then markup with no `s`, and then an `<svg` start tag for an
/// SVG text, or nothing for plain text.
fn xml_texts() -> impl Strategy<Value = (Vec<u8>, &'static str, Option<Image>)> {
    let declarations = select(vec![
        "<?xml",
        "<?xml version=\"1.0\"?>",
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    ]);
    let end = prop_oneof![
        Just((String::new(), "text/plain")),
        "[a-z0-9 =\"/<>é]{0,12}".prop_map(|rest| (format!("<svg{rest}"), "image/svg+xml")),
    ];

    (
        select(vec!["", " ", "\n  "]),
        declarations,
        "[a-rt-z0-9 =\"/<>?!é]{0,12}",
        end,
    )
        .prop_map(|(before, declaration, markup, (end, content_type))| {
            let text = format!("{before}{declaration}{markup}{end}");
            (text.into_bytes(), content_type, None)
        })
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

/// A signature and at most 32 more bytes: fewer than the smallest PNG or
/// JPEG file, so the bytes decode as no image.
fn signature_and_bytes(signature: &'static [u8]) -> impl Strategy<Value = Vec<u8>> {
    vec(any::<u8>(), 0..=32).prop_map(move |rest| [signature, &rest].concat())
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

/// The image of these RGBA pixels in another pixel layout.
fn in_layout(pixels: RgbaImage, layout: ColorType) -> DynamicImage {
    let image = DynamicImage::ImageRgba8(pixels);
    match layout {
        ColorType::L8 => image.to_luma8().into(),
        ColorType::La8 => image.to_luma_alpha8().into(),
        ColorType::Rgb8 => image.to_rgb8().into(),
        ColorType::L16 => image.to_luma16().into(),
        ColorType::La16 => image.to_luma_alpha16().into(),
        ColorType::Rgb16 => image.to_rgb16().into(),
        ColorType::Rgba16 => image.to_rgba16().into(),
        _ => image,
    }
}

/// The file of `format` that holds the image of these RGBA pixels.
fn file(image: &Image, pixels: Vec<u8>, format: ImageFormat) -> Vec<u8> {
    let pixels =
        RgbaImage::from_raw(image.width, image.height, pixels).expect("four bytes for each pixel");
    let mut file = Vec::new();
    in_layout(pixels, image.layout)
        .write_to(&mut Cursor::new(&mut file), format)
        .expect("PNG takes every layout, and JPEG takes 8-bit gray and RGB");
    file
}

/// A PNG file in any 8-bit or 16-bit layout, or a JPEG file in 8-bit gray or
/// RGB, of an image of up to 8 by 8 pixels of any values.
fn image_files() -> impl Strategy<Value = (Vec<u8>, &'static str, Option<Image>)> {
    let formats = prop_oneof![
        select(PNG_LAYOUTS.to_vec()).prop_map(|layout| (PNG, layout)),
        select(JPEG_LAYOUTS.to_vec()).prop_map(|layout| (JPEG, layout)),
    ];

    (formats, 1..=8_u32, 1..=8_u32).prop_flat_map(|((format, layout), width, height)| {
        let image = Image {
            width,
            height,
            layout,
        };
        vec(any::<u8>(), 4 * (width * height) as usize)
            .prop_map(move |pixels| (file(&image, pixels, format.0), format.1, Some(image)))
    })
}

fn contents() -> impl Strategy<Value = (Vec<u8>, &'static str, Option<Image>)> {
    prop_oneof![
        json_documents().prop_map(|bytes| (bytes, "application/json", None)),
        svg_texts().prop_map(|bytes| (bytes, "image/svg+xml", None)),
        xml_texts(),
        plain_texts().prop_map(|bytes| (bytes, "text/plain", None)),
        signature_and_bytes(&PNG_SIGNATURE).prop_map(|bytes| (bytes, "image/png", None)),
        signature_and_bytes(&JPEG_SIGNATURE).prop_map(|bytes| (bytes, "image/jpeg", None)),
        image_files(),
        other_bytes().prop_map(|bytes| (bytes, "application/octet-stream", None)),
    ]
}

/// Every content with every option set.
fn payloads() -> impl Strategy<Value = Payload> {
    let sources = select(vec![
        InputSource::Literal,
        InputSource::File,
        InputSource::Stdin,
    ]);
    let limits = prop_oneof![0_usize..=60, Just(500_usize)];
    let flags = (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>());

    (contents(), sources, flags, limits).prop_map(
        |(
            (bytes, content_type, image),
            source,
            (optimize, gzip, esip6, skip_content_type),
            limit,
        )| {
            Payload {
                bytes,
                content_type,
                image,
                source,
                optimize,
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
        image: None,
        optimize: false,
        ..base.clone()
    }
}

/// An image file whose size and pixels come from the base: 2 to 8 pixels
/// wide, and 1 to 8 pixels high.
fn image_of(base: &Payload, format: Format, layout: ColorType, optimize: bool) -> Payload {
    let image = Image {
        width: 2 + (base.bytes.len() % 7) as u32,
        height: 1 + (base.data_uri_limit % 8) as u32,
        layout,
    };
    let pixels = base
        .bytes
        .iter()
        .copied()
        .chain(0..=u8::MAX)
        .cycle()
        .take(4 * (image.width * image.height) as usize)
        .collect();

    file_of(base, format, image, pixels, optimize)
}

/// An image file in 8-bit RGB of this size, with `optimize`, in one color
/// from the base.
fn line_of(base: &Payload, format: Format, width: u32, height: u32) -> Payload {
    let image = Image {
        width,
        height,
        layout: ColorType::Rgb8,
    };
    let color = base.bytes.first().copied().unwrap_or(0);

    file_of(
        base,
        format,
        image,
        vec![color; 4 * (width * height) as usize],
        true,
    )
}

fn file_of(
    base: &Payload,
    format: Format,
    image: Image,
    pixels: Vec<u8>,
    optimize: bool,
) -> Payload {
    Payload {
        bytes: file(&image, pixels, format.0),
        content_type: format.1,
        image: Some(image),
        optimize,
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

/// Gzip of a run of one letter from a file, whose data URI is `excess` bytes
/// longer than 10 times its gzip. Every letter and option set has such a run
/// of at most 614 letters.
fn run_at_the_ratio(base: &Payload, excess: usize) -> Payload {
    let letter = b'a' + base.bytes.first().copied().unwrap_or(0) % 26;
    (1..=1024)
        .map(|length| {
            gzip_of(
                &of_class(base, &vec![letter; length], "text/plain"),
                InputSource::File,
            )
        })
        .find(|run| {
            let data_uri = built_form(run);
            data_uri.len() == MAX_RATIO * gzip(data_uri.as_bytes()).len() + excess
        })
        .expect("a run of at most 1,024 letters")
}

fn with_limit(base: &Payload, change: impl Fn(usize) -> usize) -> Payload {
    let input = Payload {
        optimize: false,
        ..base.clone()
    };

    Payload {
        data_uri_limit: change(built_form(&input).len()),
        ..input
    }
}

/// The promise of a history that the check accepts.
fn promised_by(trace: &Trace, payload: &Payload) -> Option<Promise> {
    promised(payload, trace, &owed(payload)).ok().flatten()
}

fn change_sent(trace: &Trace, payload: &Payload, edit: impl FnOnce(&mut Sent)) -> Option<Trace> {
    let mut sent = promised_by(trace, payload)?.sent?;
    edit(&mut sent);
    trace.replace("sent", sent)
}

fn change_ready(trace: &Trace, payload: &Payload, edit: impl FnOnce(&mut Ready)) -> Option<Trace> {
    let mut ready = promised_by(trace, payload)?.ready;
    edit(&mut ready);
    trace.replace("prepared", Prepared::Ready(ready))
}

/// A WebP data URI of these bytes in place of the converted image.
fn with_webp(trace: &Trace, payload: &Payload, webp: &[u8]) -> Option<Trace> {
    let data_uri = format!("{};base64,{}", header(payload, "image/webp"), base64(webp));
    let ready = promise(payload, "image/webp", &data_uri).ready;
    trace.replace("prepared", Prepared::Ready(ready))
}

oracle_property!(
    payload_prepare,
    Property {
        id: "payload-prepare",
        law: Law {
            statement: "For every input and option set, build_data_uri returns the built form of the input bytes with the content type of the input: application/json for a JSON text, which is one object, array, number, string, true, false, or null with optional white space around it; image/svg+xml for other text whose trimmed form starts with `<svg`, or starts with `<?xml` and has an `<svg` start tag, the text `<svg`, after it; text/plain for other text, so XML with no `<svg` start tag is plain text; image/png for bytes with the PNG signature, image/jpeg for bytes with the JPEG signature, and application/octet-stream for other bytes; without a WebP conversion, prepare_payload returns that content type and data_uri; sha is the SHA-256 of data_uri, and size is the count of input bytes. With optimize, PNG or JPEG input that decodes as an image gives content_type image/webp and as data_uri the built form of a WebP image with the same width and height, PNG or JPEG input that does not decode, or decodes as an image wider or taller than 16,383 pixels, gives an error and no panic, and other content is unchanged. data_uri_truncated is the first data_uri_limit characters of data_uri, and then `...` when it left characters out. With gzip set and input from a file or stdin, prepare_payload returns an error exactly when data_uri is more than 10 times the size of the gzip of data_uri that flate2 writes at its default level, the calldata is that gzip and gzipped_size is its size when the gzip is smaller than data_uri, and otherwise the calldata is the bytes of data_uri and gzipped_size is None",
            authority: "tests/payload.rs, the tests prepare_builds_and_hashes_the_data_uri to prepare_converts_png_to_webp_when_optimizing and parse_reverses_build_for_text to parse_reverses_build_for_every_byte_value; RFC 2046, section 4.2: the image subtype jpeg is the JPEG format; RFC 8259, section 2: A JSON text is a serialized value; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: text is image/svg+xml only when it is an SVG document; other XML is plain text; ESIP-7, Specification: gzipped calldata has the leading bytes 0x1F8B, is unzipped and then processed normally, and is valid only with a compression ratio of 10 or less; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: gzip bytes inside the data URI are not intended, and gzip that makes the calldata larger is a bug; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: with optimize, PNG or JPEG input that does not decode as an image is refused; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: with optimize, an image that WebP cannot hold, wider or taller than 16,383 pixels, is refused",
            limits: "generated image files of at most 8 by 8 pixels as the image encoders write them: PNG in gray, gray and alpha, RGB, and RGBA of 8 or 16 bits, and JPEG in 8-bit gray and RGB, so no palette, interlaced, animated, progressive, or CMYK file; past 8 by 8 pixels only the constructed lines of 16,383 and 16,384 pixels by 1 in 8-bit RGB, so no image of more than 16,384 pixels a side; PNG and JPEG bytes that do not decode are the signature and at most 32 more bytes; the gzip and the SHA-256 come from the libraries that production uses; JSON numbers in the range of f64, so no number such as `1e400`, which serde_json does not read; other generated inputs of at most 100 bytes and constructed ones of at most 4,096",
        },
        owns: &[
            "src/encode.rs#prepare_payload",
            "src/encode.rs#build_data_uri",
        ],
        oracle: Prepare,
        histories: Histories::generated(payloads())
            .fixed_seeds(&[1, 2])
            .state(JSON_INPUT)
            .state(JSON_VALUE)
            .state(SVG_INPUT)
            .state(XML_SVG)
            .state(TEXT_INPUT)
            .state(XML_TEXT)
            .state(SVG_TAG_IN_TEXT)
            .state(PNG_INPUT)
            .state(JPEG_INPUT)
            .state(OTHER_BYTES)
            .state(NO_INPUT)
            .state(A_KEPT_IMAGE)
            .state(GZIP_OF_A_FILE)
            .state(GZIP_OF_A_LITERAL)
            .state(NO_GZIP)
            .state(AT_THE_RATIO)
            .state(PAST_THE_RATIO)
            .state(GZIP_NOT_SMALLER)
            .state(A_CUT_PREVIEW)
            .state(A_WHOLE_PREVIEW)
            .state(A_LIMIT_AT_THE_END)
            .state(OPTIMIZE)
            .state(A_CONVERSION)
            .state(A_GRAY_CONVERSION)
            .state(A_DEEP_CONVERSION)
            .state(NO_IMAGE)
            .state(AT_THE_WEBP_SIDE)
            .state(PAST_THE_WEBP_SIDE)
            .constructed("a JSON object", &[JSON_INPUT], |base| {
                of_class(base, br#"{"name":"test","list":[1,2,3]}"#, "application/json")
            })
            .constructed("a JSON number with an exponent", &[JSON_VALUE, JSON_INPUT], |base| {
                of_class(base, b" -1.5E+3\n", "application/json")
            })
            .constructed("a JSON string with escapes", &[JSON_VALUE, JSON_INPUT], |base| {
                of_class(base, br#""caf\u00e9 \/ \"<svg\"""#, "application/json")
            })
            .constructed("an SVG after a line break", &[SVG_INPUT], |base| {
                let svg = b"\n<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
                of_class(base, svg, "image/svg+xml")
            })
            .constructed("an SVG after an XML declaration and a doctype", &[XML_SVG, SVG_INPUT], |base| {
                let svg = concat!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
                    "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" ",
                    "\"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\n",
                    "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
                );
                of_class(base, svg.as_bytes(), "image/svg+xml")
            })
            .constructed("text with a percent and a multi-byte character", &[TEXT_INPUT], |base| {
                of_class(base, "hello 100% \u{e9}toile".as_bytes(), "text/plain")
            })
            .constructed("an XML note about an svg", &[XML_TEXT, TEXT_INPUT], |base| {
                let note = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<note>an svg icon</note>";
                of_class(base, note, "text/plain")
            })
            .constructed("text with an SVG after a word", &[SVG_TAG_IN_TEXT, TEXT_INPUT], |base| {
                of_class(base, b"icon: <svg xmlns=\"http://www.w3.org/2000/svg\"/>", "text/plain")
            })
            .constructed("the PNG signature alone", &[PNG_INPUT], |base| {
                of_class(base, &PNG_SIGNATURE, "image/png")
            })
            .constructed("the JPEG signature alone", &[JPEG_INPUT], |base| {
                of_class(base, &JPEG_SIGNATURE, "image/jpeg")
            })
            .constructed("every byte value", &[OTHER_BYTES], |base| {
                let every: Vec<u8> = (0..=u8::MAX).collect();
                of_class(base, &every, "application/octet-stream")
            })
            .constructed("no bytes", &[NO_INPUT, TEXT_INPUT], |base| {
                of_class(base, b"", "text/plain")
            })
            .constructed("a PNG image", &[A_KEPT_IMAGE, PNG_INPUT], |base| {
                image_of(base, PNG, ColorType::Rgba8, false)
            })
            .constructed("a JPEG image", &[A_KEPT_IMAGE, JPEG_INPUT], |base| {
                image_of(base, JPEG, ColorType::Rgb8, false)
            })
            .constructed("gzip of a file", &[GZIP_OF_A_FILE], |base| {
                gzip_of(base, InputSource::File)
            })
            .constructed("gzip of stdin", &[GZIP_OF_A_FILE], |base| {
                gzip_of(base, InputSource::Stdin)
            })
            .constructed("gzip of a repeated word from a file", &[GZIP_OF_A_FILE, TEXT_INPUT], |base| {
                let words = ["hello"; 20].join(" ");
                gzip_of(&of_class(base, words.as_bytes(), "text/plain"), InputSource::File)
            })
            .constructed("gzip of a literal", &[GZIP_OF_A_LITERAL], |base| {
                let input = Payload {
                    optimize: false,
                    ..base.clone()
                };
                gzip_of(&input, InputSource::Literal)
            })
            .constructed("a file without gzip", &[NO_GZIP], |base| Payload {
                gzip: false,
                source: InputSource::File,
                ..base.clone()
            })
            .constructed("gzip of a short text from a file", &[GZIP_NOT_SMALLER, GZIP_OF_A_FILE, TEXT_INPUT], |base| {
                let word = b"hello".map(|byte| byte + base.bytes.first().copied().unwrap_or(0) % 2);
                gzip_of(&of_class(base, &word, "text/plain"), InputSource::File)
            })
            .constructed("gzip as large as its data URI", &[GZIP_NOT_SMALLER, GZIP_OF_A_FILE, TEXT_INPUT], |base| {
                let seed = usize::from(base.bytes.first().copied().unwrap_or(0));
                (1..400)
                    .map(|length| {
                        let letters: Vec<u8> = (0..length)
                            .map(|at| b'a' + u8::try_from((at * at + 7 * at + 13 * seed) % 26).unwrap_or(0))
                            .collect();
                        gzip_of(&of_class(base, &letters, "text/plain"), InputSource::File)
                    })
                    .find(|payload| {
                        let data_uri = built_form(payload);
                        gzip(data_uri.as_bytes()).len() == data_uri.len()
                    })
                    .expect("letters whose data URI is as large as its gzip")
            })
            .constructed("gzip at exactly 10 times", &[AT_THE_RATIO, GZIP_OF_A_FILE], |base| {
                run_at_the_ratio(base, 0)
            })
            .constructed("gzip at one byte past 10 times", &[PAST_THE_RATIO, GZIP_OF_A_FILE], |base| {
                run_at_the_ratio(base, 1)
            })
            .constructed("gzip of 4,096 equal bytes", &[PAST_THE_RATIO, GZIP_OF_A_FILE], |base| {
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
            })
            .constructed("optimize for a PNG image", &[A_CONVERSION, PNG_INPUT], |base| {
                image_of(base, PNG, ColorType::Rgb8, true)
            })
            .constructed("optimize for a JPEG image", &[A_CONVERSION, JPEG_INPUT], |base| {
                image_of(base, JPEG, ColorType::Rgb8, true)
            })
            .constructed("optimize for a gray PNG image", &[A_GRAY_CONVERSION, PNG_INPUT], |base| {
                image_of(base, PNG, ColorType::L8, true)
            })
            .constructed("optimize for a gray JPEG image", &[A_GRAY_CONVERSION, JPEG_INPUT], |base| {
                image_of(base, JPEG, ColorType::L8, true)
            })
            .constructed("optimize for a PNG image of 16-bit RGBA", &[A_DEEP_CONVERSION, PNG_INPUT], |base| {
                image_of(base, PNG, ColorType::Rgba16, true)
            })
            .constructed("optimize for the PNG signature alone", &[NO_IMAGE, PNG_INPUT], |base| Payload {
                optimize: true,
                ..of_class(base, &PNG_SIGNATURE, "image/png")
            })
            .constructed("optimize for the JPEG signature alone", &[NO_IMAGE, JPEG_INPUT], |base| Payload {
                optimize: true,
                ..of_class(base, &JPEG_SIGNATURE, "image/jpeg")
            })
            .constructed("optimize for a PNG image 16,383 pixels wide", &[AT_THE_WEBP_SIDE, A_CONVERSION], |base| {
                line_of(base, PNG, MAX_WEBP_SIDE, 1)
            })
            .constructed("optimize for a JPEG image 16,383 pixels tall", &[AT_THE_WEBP_SIDE, A_CONVERSION], |base| {
                line_of(base, JPEG, 1, MAX_WEBP_SIDE)
            })
            .constructed("optimize for a PNG image 16,384 pixels wide", &[PAST_THE_WEBP_SIDE, PNG_INPUT], |base| {
                line_of(base, PNG, MAX_WEBP_SIDE + 1, 1)
            })
            .constructed("optimize for a JPEG image 16,384 pixels tall", &[PAST_THE_WEBP_SIDE, JPEG_INPUT], |base| {
                line_of(base, JPEG, 1, MAX_WEBP_SIDE + 1)
            }),
        work: None,
    }
    .calibrate_trace(
        "calldata without gzip for a file",
        CALLDATA,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, payload| {
            change_sent(trace, payload, |sent| {
                sent.calldata = lower_hex(built_form(payload).as_bytes());
                sent.gzipped_size = None;
            })
        },
    )
    .calibrate_trace(
        "a gzip larger than the data URI sent",
        CALLDATA,
        HistoryRef::Constructed("gzip of a short text from a file"),
        |trace, payload| {
            let gzip = gzip(promised_by(trace, payload)?.ready.data_uri.as_bytes());
            change_sent(trace, payload, |sent| {
                sent.calldata = lower_hex(&gzip);
                sent.gzipped_size = Some(gzip.len());
            })
        },
    )
    .calibrate_trace(
        "gzip bytes inside the data URI",
        CALLDATA,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, payload| {
            change_sent(trace, payload, |sent| {
                sent.calldata = lower_hex(b"data:text/plain,%1F%8B%08%00");
                sent.gzipped_size = None;
            })
        },
    )
    .calibrate_trace(
        "the gzip of the input bytes",
        CALLDATA,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, payload| {
            let gzip = gzip(&payload.bytes);
            change_sent(trace, payload, |sent| {
                sent.calldata = lower_hex(&gzip);
                sent.gzipped_size = Some(gzip.len());
            })
        },
    )
    .calibrate_trace(
        "the size of the input as the gzipped size",
        CALLDATA,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, payload| {
            change_sent(trace, payload, |sent| sent.gzipped_size = Some(payload.bytes.len()))
        },
    )
    .calibrate_trace(
        "gzip of literal input",
        CALLDATA,
        HistoryRef::Constructed("gzip of a literal"),
        |trace, payload| {
            let gzip = gzip(promised_by(trace, payload)?.ready.data_uri.as_bytes());
            change_sent(trace, payload, |sent| {
                sent.calldata = lower_hex(&gzip);
                sent.gzipped_size = Some(gzip.len());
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
        "a refusal at exactly 10 times",
        CALLDATA,
        HistoryRef::Constructed("gzip at exactly 10 times"),
        |trace, _| trace.replace("prepared", Prepared::Refused),
    )
    .with_difference("refused a payload whose calldata ESIP-7 accepts")
    .calibrate_trace(
        "calldata at one byte past 10 times",
        CALLDATA,
        HistoryRef::Constructed("gzip at one byte past 10 times"),
        |trace, payload| {
            let ready = promise(payload, payload.content_type, &built_form(payload)).ready;
            trace.replace("prepared", Prepared::Ready(ready))
        },
    )
    .with_difference("returned calldata that ESIP-7 rejects")
    .calibrate_trace(
        "the digest of the gzip bytes",
        IDENTITY,
        HistoryRef::Constructed("gzip of a repeated word from a file"),
        |trace, payload| {
            change_ready(trace, payload, |ready| {
                ready.data_uri = "data:text/plain,%1F%8B%08%00".to_string();
                ready.sha = lower_hex(&Sha256::digest(ready.data_uri.as_bytes()));
            })
        },
    )
    .calibrate_trace(
        "the size of the data URI as the size",
        IDENTITY,
        HistoryRef::Constructed("a JSON object"),
        |trace, payload| change_ready(trace, payload, |ready| ready.size = ready.data_uri.len()),
    )
    .calibrate_trace(
        "a JSON object as plain text",
        IDENTITY,
        HistoryRef::Constructed("a JSON object"),
        |trace, payload| {
            change_ready(trace, payload, |ready| ready.content_type = "text/plain".to_string())
        },
    )
    .calibrate_trace(
        "an XML note as an SVG image",
        IDENTITY,
        HistoryRef::Constructed("an XML note about an svg"),
        |trace, payload| {
            let svg = Payload {
                content_type: "image/svg+xml",
                ..payload.clone()
            };
            let ready = promise(&svg, svg.content_type, &built_form(&svg)).ready;
            trace.replace("prepared", Prepared::Ready(ready))
        },
    )
    .calibrate_trace(
        "the PNG image kept",
        WEBP,
        HistoryRef::Constructed("optimize for a PNG image"),
        |trace, payload| {
            let ready = promise(payload, payload.content_type, &built_form(payload)).ready;
            trace.replace("prepared", Prepared::Ready(ready))
        },
    )
    .with_difference("not image/webp")
    .calibrate_trace(
        "no WebP bytes",
        WEBP,
        HistoryRef::Constructed("optimize for a JPEG image"),
        |trace, payload| with_webp(trace, payload, &[]),
    )
    .with_difference("no WebP image")
    .calibrate_trace(
        "a WebP image of one pixel",
        WEBP,
        HistoryRef::Constructed("optimize for a PNG image"),
        |trace, payload| {
            let webp = webp::Encoder::from_rgba(&[0, 0, 0, 255], 1, 1).encode(100.0);
            with_webp(trace, payload, &webp)
        },
    )
    .with_difference("is 1x1 pixels")
    .calibrate_trace(
        "a refusal of a gray image",
        WEBP,
        HistoryRef::Constructed("optimize for a gray PNG image"),
        |trace, _| trace.replace("prepared", Prepared::Refused),
    )
    .with_difference("returned no data URI for an image that decodes")
    .calibrate_trace(
        "a panic for an image wider than WebP holds",
        WEBP,
        HistoryRef::Constructed("optimize for a PNG image 16,384 pixels wide"),
        |trace, _| {
            let panic = "called `Result::unwrap()` on an `Err` value: VP8_ENC_ERROR_BAD_DIMENSION";
            trace.replace("prepared", Prepared::Panicked(panic.to_string()))
        },
    )
    .calibrate_trace(
        "the PNG signature kept",
        WEBP,
        HistoryRef::Constructed("optimize for the PNG signature alone"),
        |trace, payload| {
            let ready = promise(payload, payload.content_type, &built_form(payload)).ready;
            trace.replace("prepared", Prepared::Ready(ready))
        },
    )
    .calibrate_trace(
        "a cut preview without the dots",
        PREVIEW,
        HistoryRef::Constructed("a preview that is one character short"),
        |trace, payload| {
            let preview = promised_by(trace, payload)?.preview;
            trace.replace("preview", preview.trim_end_matches('.').to_string())
        },
    )
    .calibrate_trace(
        "dots after a whole preview",
        PREVIEW,
        HistoryRef::Constructed("a limit at the end"),
        |trace, payload| {
            let preview = promised_by(trace, payload)?.preview;
            trace.replace("preview", format!("{preview}..."))
        },
    )
);
