//! This oracle owns the digest that `compute_data_digest` returns for one
//! input string, and the gas that `estimate_gas` returns for calldata and a
//! buffer. It owns those two functions in `src/digest.rs`.
//!
//! ```text
//! compute_data_digest("data:,A")           // Ok((sha256 of "data:,A", "646174613a2c41", "data:,A"))
//! compute_data_digest("0x646174613A2C41")  // the same result, with or without "0x", in either letter case
//! compute_data_digest("646174613aff")      // Err(..), because the bytes are not text
//! compute_data_digest("hello")             // Err(..), and so is every other input
//! estimate_gas(&[0, 0, 7], 5)              // 21_000 + 10 + 10 + 40 + 5
//! estimate_gas(b"hello", u64::MAX)         // u64::MAX, and no panic
//! ```
//!
//! The input `646174613a2c41` is the hex of `data:,A`, so what does
//! `646174613A2C41` give? The same bytes are written with upper-case letters.
//! A function that looks for the lower-case text `646174613a` at the start
//! rejects it, and accepts `646174613a2C41`, where the upper-case letter comes
//! later.
//!
//! One digest. An input has one of three spellings of a data URI: the text
//! itself, which starts with `data:`, the hex of its UTF-8 bytes, and `0x` and
//! that hex. For every data URI, each spelling, with each hex letter in either
//! case, returns the SHA-256 of the text as lower-case hex, the lower-case hex
//! of the text, and the text. Every other input is an error: text with another
//! start, hex of other text, hex of bytes that are not UTF-8, and hex with an
//! odd count or with a character that is not a digit. The SHA-256 of the data
//! URI identifies an ethscription, so two answers for one data URI are two
//! identities. The doc comment of `compute_data_digest` names the spellings.
//! Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: the
//! letter case of the hex does not change the answer.
//!
//! Gas. For every byte string and buffer, `estimate_gas` returns 21,000, plus
//! 10 for each zero byte, plus 40 for each other byte, plus the buffer, and
//! `u64::MAX` when that sum is larger. EIP-7623 counts a zero byte as one
//! token and every other byte as four, and it charges a transaction that only
//! carries calldata 21,000 and 10 for each token. Decision by Charlike Mike
//! Reagent (GitHub tunnckoCore), 2026-12-09: `estimate_gas` follows EIP-7623,
//! and a panic on a large buffer is a bug. A lower estimate shows a cost that
//! the chain does not accept.
//!
//! The model reads only the history. The first property writes each input
//! from parts, so the data URI of a valid spelling is known without a parse,
//! and an input of another kind is invalid by construction. The model takes
//! the SHA-256 from the `sha2` crate, the library that production uses: the
//! oracle shows which bytes are hashed, and it does not test the hash
//! function. The second property generates byte strings with many zero bytes,
//! and buffers of every size. Its constructed histories hold a sum at the
//! limit and one past it. The driver records the result of each call, and the
//! message of a panic of `estimate_gas`. The check compares each result
//! exactly.
//!
//! The oracle does not establish the following. The text of an error has no
//! law. Generated data URIs hold at most 24 characters after `data:`, and
//! generated calldata at most 64 bytes. `compute_digest`,
//! `compute_name_digest`, and `compute_bytes_digest` have no law here.

use ethscriptions_sdk::digest::{compute_data_digest, estimate_gas};
use orckales_core::proptest::collection::vec;
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::serde::Serialize;
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, caught, differs,
    oracle_property,
};
use sha2::{Digest, Sha256};

const ONE_DIGEST: &str = "one digest";
const GAS: &str = "gas";

const THE_TEXT: &str = "the text itself";
const HEX: &str = "hex";
const PREFIXED_HEX: &str = "prefixed hex";
const UPPER_CASE_START: &str = "an upper-case letter in the first five pairs";
const UPPER_CASE_LATER: &str = "an upper-case letter after the first five pairs";
const A_MULTI_BYTE_CHARACTER: &str = "a multi-byte character";
const ANOTHER_START: &str = "text with another start";
const HEX_OF_OTHER_TEXT: &str = "hex of other text";
const HEX_OF_OTHER_BYTES: &str = "hex of bytes that are not text";
const BROKEN_HEX: &str = "broken hex";

const A_ZERO_BYTE: &str = "a zero byte";
const ANOTHER_BYTE: &str = "another byte";
const NO_CALLDATA: &str = "no calldata";
const AT_THE_LIMIT: &str = "a sum at the limit";
const PAST_THE_LIMIT: &str = "a sum past the limit";

const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";

/// EIP-7623: the gas of a transaction with no calldata.
const BASE_GAS: u128 = 21_000;
/// EIP-7623: 10 gas for each token, and a zero byte is one token.
const ZERO_BYTE_GAS: u128 = 10;
/// EIP-7623: 10 gas for each token, and every other byte is four tokens.
const OTHER_BYTE_GAS: u128 = 40;

/// One input of `compute_data_digest`. `text` is the data URI when the
/// grammar wrote the input as a spelling of one.
#[derive(Clone, Debug)]
struct Input {
    input: String,
    text: Option<String>,
    kind: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(crate = "orckales_core::serde")]
enum Digested {
    Of {
        sha: String,
        hex: String,
        text: String,
    },
    Error,
}

fn lower_hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for &byte in bytes {
        text.push(char::from(LOWER_HEX[usize::from(byte >> 4)]));
        text.push(char::from(LOWER_HEX[usize::from(byte & 15)]));
    }

    text
}

/// The hex text with each letter in the case that `upper` gives its position.
fn cased(hex: &str, upper: &[bool]) -> String {
    hex.chars()
        .enumerate()
        .map(
            |(position, character)| match upper.get(position % upper.len().max(1)) {
                Some(true) => character.to_ascii_uppercase(),
                _ => character,
            },
        )
        .collect()
}

struct OneDigest;

impl Oracle for OneDigest {
    type History = Input;
    type Expected = Digested;

    /// One digest: the three values follow from the data URI alone, and an
    /// input that spells none is an error.
    fn model(&self, input: &Input, _trace: &Trace) -> Digested {
        let Some(text) = &input.text else {
            return Digested::Error;
        };

        Digested::Of {
            sha: lower_hex(&Sha256::digest(text.as_bytes())),
            hex: lower_hex(text.as_bytes()),
            text: text.clone(),
        }
    }

    fn driver(&self, input: &Input, observe: &mut Observer) {
        let digested = match compute_data_digest(&input.input) {
            Ok((sha, hex, text)) => Digested::Of { sha, hex, text },
            Err(_) => Digested::Error,
        };
        observe.observe("digest", digested);
    }

    fn check(&self, _input: &Input, trace: &Trace, owed: &Digested) -> Verdict {
        differs("digest", ONE_DIGEST, trace.first("digest"), Some(owed))
    }

    fn reached(&self, input: &Input, _trace: &Trace, _owed: &Digested) -> Vec<String> {
        let hex = input.text.is_some() && !input.input.starts_with("data:");
        let digits = input.input.strip_prefix("0x").unwrap_or(&input.input);
        let upper = |digits: &str| {
            digits
                .chars()
                .any(|character| character.is_ascii_uppercase())
        };
        let start = digits.get(..10).unwrap_or(digits);
        let later = digits.get(10..).unwrap_or("");
        let multi_byte = input.text.as_ref().is_some_and(|text| !text.is_ascii());

        entered(&[
            (input.kind, true),
            (UPPER_CASE_START, hex && upper(start)),
            (UPPER_CASE_LATER, hex && upper(later)),
            (A_MULTI_BYTE_CHARACTER, multi_byte),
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

fn spelling(kind: &'static str, input: String, text: &str) -> Input {
    Input {
        input,
        text: Some(text.to_string()),
        kind,
    }
}

fn invalid(kind: &'static str, input: String) -> Input {
    Input {
        input,
        text: None,
        kind,
    }
}

fn as_text(text: &str) -> Input {
    spelling(THE_TEXT, text.to_string(), text)
}

fn as_hex(text: &str, upper: &[bool]) -> Input {
    spelling(HEX, cased(&lower_hex(text.as_bytes()), upper), text)
}

fn as_prefixed_hex(text: &str, upper: &[bool]) -> Input {
    let hex = cased(&lower_hex(text.as_bytes()), upper);
    spelling(PREFIXED_HEX, format!("0x{hex}"), text)
}

/// Data URIs: `data:` and up to 24 characters of any kind, or of the kinds
/// that a data URI holds.
fn data_uris() -> impl Strategy<Value = String> {
    let rest = prop_oneof![
        "[a-z/;=,%0-9A-F é€😀]{0,24}",
        vec(any::<char>(), 0..12).prop_map(String::from_iter),
    ];

    rest.prop_map(|rest| format!("data:{rest}"))
}

/// Text that is not a data URI and holds a character that is not a hex digit.
fn other_texts() -> impl Strategy<Value = String> {
    let starts = select(vec![
        "x", " data:", "DATA:", "Data:", "date:", "dat", "0xdata:", "http://",
    ]);

    (starts, "[g-z ,%:/]{0,12}").prop_map(|(start, rest)| format!("{start}{rest}"))
}

/// Byte strings that start with `data:` and are not UTF-8.
fn other_bytes() -> impl Strategy<Value = Vec<u8>> {
    let broken = select(vec![
        vec![0xff],
        vec![0xc3],
        vec![0xe2, 0x82],
        vec![0x80, 0x41],
    ]);

    ("[a-z,;/]{0,8}", broken)
        .prop_map(|(rest, broken)| [b"data:".as_slice(), rest.as_bytes(), &broken].concat())
}

/// Hex of a data URI that is not pairs of digits: one digit less, one
/// character that is not a digit, or a text before it that is not the prefix.
fn broken_hex() -> impl Strategy<Value = String> {
    let breaks = select(vec!["odd", "letter", "0X", "0x0x", " "]);

    (data_uris(), breaks).prop_map(|(text, kind)| {
        let hex = lower_hex(text.as_bytes());
        match kind {
            "odd" => hex[..hex.len() - 1].to_string(),
            "letter" => format!("{}g", &hex[..hex.len() - 1]),
            before => format!("{before}{hex}"),
        }
    })
}

fn inputs() -> impl Strategy<Value = Input> {
    let cases = vec(any::<bool>(), 0..=8);

    prop_oneof![
        2 => data_uris().prop_map(|text| as_text(&text)),
        3 => (data_uris(), cases.clone()).prop_map(|(text, upper)| as_hex(&text, &upper)),
        3 => (data_uris(), cases.clone()).prop_map(|(text, upper)| as_prefixed_hex(&text, &upper)),
        1 => other_texts().prop_map(|text| invalid(ANOTHER_START, text)),
        1 => (other_texts(), cases.clone(), any::<bool>()).prop_map(|(text, upper, prefix)| {
            let prefix = if prefix { "0x" } else { "" };
            let hex = cased(&lower_hex(text.as_bytes()), &upper);
            invalid(HEX_OF_OTHER_TEXT, format!("{prefix}{hex}"))
        }),
        1 => (other_bytes(), cases).prop_map(|(bytes, upper)| {
            invalid(HEX_OF_OTHER_BYTES, cased(&lower_hex(&bytes), &upper))
        }),
        1 => broken_hex().prop_map(|hex| invalid(BROKEN_HEX, hex)),
    ]
}

/// The data URI of the base, or `data:,` and the input of a base that spells none.
fn data_uri_of(base: &Input) -> String {
    match &base.text {
        Some(text) => text.clone(),
        None => format!("data:,{}", base.input),
    }
}

oracle_property!(
    data_digest,
    Property {
        id: "data-digest",
        law: Law {
            statement: "For every text that starts with `data:`, compute_data_digest of the text, of the hex of its UTF-8 bytes, and of `0x` and that hex, with each hex letter in either case, returns the SHA-256 of the text as lower-case hex, the lower-case hex of the text, and the text. Every other input is an error",
            authority: "src/digest.rs, the doc comment of compute_data_digest; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: the letter case of the hex does not change the answer",
            limits: "data URIs of at most 24 generated characters after `data:`; it says nothing about the text of an error, and it does not test the SHA-256 function",
        },
        owns: &["src/digest.rs#compute_data_digest"],
        oracle: OneDigest,
        histories: Histories::generated(inputs())
            .fixed_seeds(&[1, 2])
            .state(THE_TEXT)
            .state(HEX)
            .state(PREFIXED_HEX)
            .state(UPPER_CASE_START)
            .state(UPPER_CASE_LATER)
            .state(A_MULTI_BYTE_CHARACTER)
            .state(ANOTHER_START)
            .state(HEX_OF_OTHER_TEXT)
            .state(HEX_OF_OTHER_BYTES)
            .state(BROKEN_HEX)
            .constructed("a data URI as text", &[THE_TEXT], |base| as_text(&data_uri_of(base)))
            .constructed("lower-case hex", &[HEX], |base| as_hex(&data_uri_of(base), &[]))
            .constructed(
                "upper-case hex",
                &[HEX, UPPER_CASE_START],
                |base| as_hex(&data_uri_of(base), &[true]),
            )
            .constructed(
                "prefixed hex with one upper-case letter at the start",
                &[PREFIXED_HEX, UPPER_CASE_START],
                |base| {
                    let hex = lower_hex(data_uri_of(base).as_bytes()).replacen("3a", "3A", 1);
                    spelling(PREFIXED_HEX, format!("0x{hex}"), &data_uri_of(base))
                },
            )
            .constructed(
                "hex with upper-case letters after the start only",
                &[HEX, UPPER_CASE_LATER],
                |base| {
                    let text = format!("{}*", data_uri_of(base));
                    let hex = lower_hex(text.as_bytes());
                    let later = hex[10..].to_ascii_uppercase();
                    spelling(HEX, format!("{}{later}", &hex[..10]), &text)
                },
            )
            .constructed(
                "hex of a multi-byte character",
                &[HEX, A_MULTI_BYTE_CHARACTER],
                |base| as_hex(&format!("{}€", data_uri_of(base)), &[]),
            )
            .constructed("a start in upper case", &[ANOTHER_START], |base| {
                invalid(ANOTHER_START, data_uri_of(base).replacen("data:", "DATA:", 1))
            })
            .constructed("hex of a start in upper case", &[HEX_OF_OTHER_TEXT], |base| {
                let text = data_uri_of(base).replacen("data:", "DATA:", 1);
                invalid(HEX_OF_OTHER_TEXT, lower_hex(text.as_bytes()))
            })
            .constructed("hex of no text", &[HEX_OF_OTHER_TEXT], |_| {
                invalid(HEX_OF_OTHER_TEXT, String::new())
            })
            .constructed("hex of a cut character", &[HEX_OF_OTHER_BYTES], |base| {
                let bytes = [data_uri_of(base).as_bytes(), &[0xe2, 0x82]].concat();
                invalid(HEX_OF_OTHER_BYTES, lower_hex(&bytes))
            })
            .constructed("hex with one digit less", &[BROKEN_HEX], |base| {
                let hex = lower_hex(data_uri_of(base).as_bytes());
                invalid(BROKEN_HEX, hex[..hex.len() - 1].to_string())
            }),
        work: None,
    }
    .calibrate_trace(
        "upper-case hex rejected",
        ONE_DIGEST,
        HistoryRef::Constructed("upper-case hex"),
        |trace, _| trace.replace("digest", Digested::Error),
    )
    .calibrate_trace(
        "the digest of the hex text",
        ONE_DIGEST,
        HistoryRef::Constructed("lower-case hex"),
        |trace, input| {
            let text = input.text.clone()?;
            let wrong = Digested::Of {
                sha: lower_hex(&Sha256::digest(input.input.as_bytes())),
                hex: lower_hex(text.as_bytes()),
                text,
            };
            trace.replace("digest", wrong)
        },
    )
    .calibrate_trace(
        "the hex as it was written",
        ONE_DIGEST,
        HistoryRef::Constructed("upper-case hex"),
        |trace, input| {
            let text = input.text.clone()?;
            let wrong = Digested::Of {
                sha: lower_hex(&Sha256::digest(text.as_bytes())),
                hex: input.input.clone(),
                text,
            };
            trace.replace("digest", wrong)
        },
    )
    .calibrate_trace(
        "bytes that are not text shown with replacement characters",
        ONE_DIGEST,
        HistoryRef::Constructed("hex of a cut character"),
        |trace, input| {
            let bytes: Vec<u8> = (0..input.input.len())
                .step_by(2)
                .filter_map(|at| u8::from_str_radix(&input.input[at..at + 2], 16).ok())
                .collect();
            let wrong = Digested::Of {
                sha: lower_hex(&Sha256::digest(&bytes)),
                hex: input.input.clone(),
                text: String::from_utf8_lossy(&bytes).into_owned(),
            };
            trace.replace("digest", wrong)
        },
    )
    .calibrate_trace(
        "hex of other text accepted",
        ONE_DIGEST,
        HistoryRef::Constructed("hex of a start in upper case"),
        |trace, input| {
            let wrong = Digested::Of {
                sha: String::new(),
                hex: input.input.clone(),
                text: String::new(),
            };
            trace.replace("digest", wrong)
        },
    )
);

/// One call of `estimate_gas`.
#[derive(Clone, Debug)]
struct Calldata {
    bytes: Vec<u8>,
    buffer: u64,
}

struct Gas;

/// Gas: the sum before the limit of the return type.
fn gas_sum(calldata: &Calldata) -> u128 {
    let zeros = calldata.bytes.iter().filter(|&&byte| byte == 0).count() as u128;
    let others = calldata.bytes.len() as u128 - zeros;

    BASE_GAS + ZERO_BYTE_GAS * zeros + OTHER_BYTE_GAS * others + u128::from(calldata.buffer)
}

impl Oracle for Gas {
    type History = Calldata;
    type Expected = u64;

    fn model(&self, calldata: &Calldata, _trace: &Trace) -> u64 {
        u64::try_from(gas_sum(calldata)).unwrap_or(u64::MAX)
    }

    fn driver(&self, calldata: &Calldata, observe: &mut Observer) {
        match caught(|| estimate_gas(&calldata.bytes, calldata.buffer)) {
            Ok(gas) => observe.observe("gas", gas),
            Err(panic) => observe.observe("panic", panic),
        }
    }

    fn check(&self, _calldata: &Calldata, trace: &Trace, gas: &u64) -> Verdict {
        differs("panic", GAS, trace.first("panic"), None::<&str>)
            .and(|| differs("gas", GAS, trace.first("gas"), Some(gas)))
    }

    fn reached(&self, calldata: &Calldata, _trace: &Trace, _gas: &u64) -> Vec<String> {
        let sum = gas_sum(calldata);

        entered(&[
            (A_ZERO_BYTE, calldata.bytes.contains(&0)),
            (ANOTHER_BYTE, calldata.bytes.iter().any(|&byte| byte != 0)),
            (NO_CALLDATA, calldata.bytes.is_empty()),
            (AT_THE_LIMIT, sum == u128::from(u64::MAX)),
            (PAST_THE_LIMIT, sum > u128::from(u64::MAX)),
        ])
    }
}

/// Calldata with a zero byte in about half of its places, and a buffer that
/// is small in half of the histories and any `u64` in the rest.
fn calldata() -> impl Strategy<Value = Calldata> {
    let bytes = vec(prop_oneof![Just(0_u8), any::<u8>()], 0..=64);
    let buffers = prop_oneof![0_u64..=1_000_000, any::<u64>()];

    (bytes, buffers).prop_map(|(bytes, buffer)| Calldata { bytes, buffer })
}

/// The base with one zero byte and one other byte more, and the buffer that
/// puts the sum `past` above the limit.
fn near_the_limit(base: &Calldata, past: u64) -> Calldata {
    let bytes = [base.bytes.as_slice(), &[0, 7]].concat();
    let without_buffer = gas_sum(&Calldata {
        bytes: bytes.clone(),
        buffer: 0,
    });
    let room = u128::from(u64::MAX) - without_buffer;

    Calldata {
        bytes,
        buffer: u64::try_from(room).unwrap_or(u64::MAX) + past,
    }
}

oracle_property!(
    gas_estimate,
    Property {
        id: "gas-estimate",
        law: Law {
            statement: "For every byte string and buffer, estimate_gas returns 21,000, plus 10 for each zero byte, plus 40 for each other byte, plus the buffer, and u64::MAX when that sum is larger than u64::MAX",
            authority: "EIP-7623, Specification: a zero byte is one token and every other byte is four, and a transaction pays at least 21000 + 10 * tokens_in_calldata; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: estimate_gas follows EIP-7623, and a panic on a large buffer is a bug",
            limits: "calldata of at most 64 generated bytes and 67 constructed ones; a transaction that runs contract code or creates a contract pays more than this sum",
        },
        owns: &["src/digest.rs#estimate_gas"],
        oracle: Gas,
        histories: Histories::generated(calldata())
            .fixed_seeds(&[1, 2])
            .state(A_ZERO_BYTE)
            .state(ANOTHER_BYTE)
            .state(NO_CALLDATA)
            .state(AT_THE_LIMIT)
            .state(PAST_THE_LIMIT)
            .constructed("both kinds of byte", &[A_ZERO_BYTE, ANOTHER_BYTE], |base| Calldata {
                bytes: [base.bytes.as_slice(), &[0, 7, 0]].concat(),
                buffer: base.buffer % 1_000_000,
            })
            .constructed("zero bytes only", &[A_ZERO_BYTE], |base| Calldata {
                bytes: vec![0; base.bytes.len() + 1],
                buffer: base.buffer % 1_000_000,
            })
            .constructed("a buffer and no calldata", &[NO_CALLDATA], |base| Calldata {
                bytes: Vec::new(),
                buffer: base.buffer % 1_000_000,
            })
            .constructed(
                "the largest sum that fits",
                &[AT_THE_LIMIT, A_ZERO_BYTE, ANOTHER_BYTE],
                |base| near_the_limit(base, 0),
            )
            .constructed(
                "one past the largest sum",
                &[PAST_THE_LIMIT, A_ZERO_BYTE, ANOTHER_BYTE],
                |base| near_the_limit(base, 1),
            ),
        work: None,
    }
    .calibrate_trace(
        "the prices before EIP-7623",
        GAS,
        HistoryRef::Constructed("both kinds of byte"),
        |trace, calldata| {
            let zeros = calldata.bytes.iter().filter(|&&byte| byte == 0).count() as u64;
            let others = calldata.bytes.len() as u64 - zeros;
            trace.replace("gas", 21_000 + 4 * zeros + 16 * others + calldata.buffer)
        },
    )
    .calibrate_trace(
        "a zero byte at the price of another byte",
        GAS,
        HistoryRef::Constructed("zero bytes only"),
        |trace, calldata| {
            let bytes = calldata.bytes.len() as u64;
            trace.replace("gas", 21_000 + 40 * bytes + calldata.buffer)
        },
    )
    .calibrate_trace(
        "a sum that starts again at zero",
        GAS,
        HistoryRef::Constructed("one past the largest sum"),
        |trace, _| trace.replace("gas", 0_u64),
    )
    .calibrate_driver(
        "the panic of a sum past the limit",
        GAS,
        HistoryRef::Constructed("one past the largest sum"),
        |_, observe| observe.observe("panic", "attempt to add with overflow"),
    )
);
