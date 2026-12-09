//! This oracle owns the datetime text that the SDK builds from an upstream
//! `block_timestamp`: `block_datetime` of a record, of `Record::numbers`, of a
//! transfer, and of the pulse feed, and `latest_transfer_datetime` of
//! `Record::owners`. It owns `timestamp_to_datetime` and
//! `strip_trailing_dot_zero` in `src/normalize.rs`.
//!
//! ```text
//! Record::from(raw).normalized.block_datetime
//!     // "2023-11-14T22:13:20.000Z" when block_timestamp is 1700000000, "1700000000", or "1700000000.0"
//!     // "" when block_timestamp is missing, "abc", 1700000000.5, -1, or 253402300800
//! record.transfers()[0].block_datetime, record.owners().latest_transfer_datetime
//!     // the same text for the same block_timestamp
//! client.fetch_recent_pulse(query).await?.result[0].block_datetime
//!     // the same text for the same block_timestamp
//! ```
//!
//! Each surface can call chrono on its own, and the plausible calls disagree.
//! `to_rfc3339()` writes 1700000000 as `2023-11-14T22:13:20+00:00`, and
//! `parse().unwrap_or(0)` turns "1700000000.0", 1700000000.5, and a missing
//! field into `1970-01-01T00:00:00.000Z`, a real second that the block does
//! not have. Chrono also writes 253402300800 as `+10000-01-01T00:00:00.000Z`
//! and -62167219201 as `-0001-12-31T23:59:59.000Z`, which are not the form.
//!
//! Three parts decide the text. The whole count is the value read as a number
//! of seconds: a JSON number with no fraction, or ASCII digits as text, with
//! or without one `.0` ending, which upstream writes for some numbers. The
//! range runs from 0, the first second of 1970, to 253402300799, the last
//! second of 9999. The form writes that second in UTC, with milliseconds that
//! are always zero.
//!
//! Whole seconds. For every upstream `block_timestamp` that is a whole count
//! in the range, each datetime above is that second in UTC, as
//! YYYY-MM-DDTHH:MM:SS.000Z. A JSON number such as 1700000000.0 or -0.0 has no
//! fraction, so it is a whole count. When the law breaks, a pulse event and a
//! record give two texts for one second.
//!
//! No datetime. For every other value, each datetime above is "": no field,
//! `null`, empty text, text that is not digits, a bool, a list, an object, a
//! fraction such as 1700000000.5 or "1700000000.5", a negative count such as
//! -1 or "-1", and a count past 253402300799, up to and past the range of
//! chrono. When the law breaks, a caller sees a real second, usually
//! 1970-01-01T00:00:00.000Z, for a block whose time is not known, or a year
//! with a sign, which a reader of the form rejects.
//!
//! Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: every
//! datetime of the SDK is UTC in the form YYYY-MM-DDTHH:MM:SS.000Z, and a
//! timestamp that is not a whole count of seconds gives an empty string.
//! Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: a block
//! timestamp is a whole count of seconds from 0 to 253402300799, the last
//! second of year 9999; any other value gives an empty string.
//!
//! The model reads the upstream value of the history. It decides the whole
//! count and the range, takes the day from chrono's calendar, and writes the
//! rest itself, so it does not share the RFC 3339 writer of production. The
//! driver builds a record without transfers and a record with one transfer,
//! both with the value, and serves the value as one event to
//! `fetch_recent_pulse` from a local stub. It records the six texts, and the
//! check compares each one with the owed text, under the law of that text.
//! Histories write a count as a JSON number, a JSON number with `.0`, digits,
//! and digits with `.0`, write half a second as a number and as text, and add
//! -0.0, no field, `null`, and values that are not numbers. A negative count
//! as text starts with `-`. Counts come from the edges of the day and the
//! calendar, the range, before 1970 and after 9999 inside the range of
//! chrono, and past both ends of chrono, with the counts at each end of these
//! and at the ends of `i64` and `u64`.
//!
//! The oracle does not establish the following. Counts below
//! -9223372036854775808 and past 18446744073709551615, where the integers of
//! a JSON number end, are not generated. Text with a plus sign, a minus sign
//! before a count of zero such as "-0", leading zeros, white space, an
//! exponent, digits of another script, or more than one zero after the point
//! is not generated, because the decisions do not say whether it is a whole
//! count. The pulse feed is observed only for a present value, because an
//! event without `block_timestamp` fails the whole response. The record and
//! its transfer carry the same value, so nothing here says which of the two
//! `latest_transfer_datetime` reads.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::OnceLock;
use std::thread;

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use ethscriptions_sdk::client::Client;
use ethscriptions_sdk::query::PulseQuery;
use ethscriptions_sdk::types::{RawEthscription, Record};
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::serde_json::{Value, from_value, json};
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, differs,
    oracle_property,
};
use tokio::runtime::{Builder, Runtime};

const WHOLE_SECONDS: &str = "whole seconds";
const NO_DATETIME: &str = "no datetime";

const A_WHOLE_NUMBER: &str = "a whole JSON number";
const A_ZERO_FRACTION: &str = "a JSON number with a zero fraction";
const MINUS_ZERO: &str = "minus zero";
const DIGITS: &str = "digits";
const DOT_ZERO: &str = "digits with a .0 ending";
const A_FRACTION: &str = "a fraction";
const NO_VALUE: &str = "no value";
const NOT_A_NUMBER: &str = "a value that is not a number";
const BEFORE_1970: &str = "a count before 1970";
const AFTER_9999: &str = "a count after 9999";
const BEFORE_CHRONO: &str = "a count before the range of chrono";
const PAST_CHRONO: &str = "a count past the range of chrono";
const THE_FIRST_SECOND: &str = "the first second of 1970";
const THE_LAST_SECOND: &str = "the last second of 9999";
const THE_LAST_SECOND_OF_1969: &str = "the last second of 1969";
const THE_FIRST_SECOND_OF_10000: &str = "the first second of 10000";

const ETHSCRIPTION: &str = "0xe7";
const TRANSFER: &str = "0xf1";
const THE_EPOCH: &str = "1970-01-01T00:00:00.000Z";

/// 9999-12-31T23:59:59Z, the last second of the range.
const LAST_SECOND_OF_9999: i128 = 253_402_300_799;

/// Counts at the edges of a minute, a day, a leap day, and a century.
const EDGES: [i128; 9] = [
    0,
    1,
    59,
    86_399,
    86_400,
    951_782_400,
    1_700_000_000,
    4_107_542_399,
    LAST_SECOND_OF_9999,
];

/// -262144-01-01T00:00:00Z, the first second that chrono represents.
fn first_second_of_chrono() -> i128 {
    DateTime::<Utc>::MIN_UTC.timestamp().into()
}

/// +262143-12-31T23:59:59Z, the last second that chrono represents.
fn last_second_of_chrono() -> i128 {
    DateTime::<Utc>::MAX_UTC.timestamp().into()
}

/// Counts at the ends of the range, of the range of chrono, and of the
/// integers of a JSON number.
fn ends() -> Vec<i128> {
    let first = first_second_of_chrono();
    let last = last_second_of_chrono();

    vec![
        -1,
        LAST_SECOND_OF_9999 + 1,
        first - 1,
        first,
        last,
        last + 1,
        i64::MIN.into(),
        i64::MAX.into(),
        i128::from(i64::MAX) + 1,
        u64::MAX.into(),
    ]
}

/// How upstream writes the count `seconds` of a stamp, or which other value it
/// sends.
#[derive(Clone, Debug)]
enum Written {
    /// 1700000000
    Number,
    /// 1700000000.0, a JSON number
    ZeroFraction,
    /// "1700000000"
    Digits,
    /// "1700000000.0"
    DotZero,
    /// 1700000000.5
    HalfNumber,
    /// "1700000000.5"
    HalfText,
    /// -0.0
    MinusZero,
    /// no `block_timestamp`
    Absent,
    Null,
    /// "abc", `true`, a list, or an object
    NotANumber(Value),
}

/// A count from -9223372036854775808 to 18446744073709551615, the integers of
/// a JSON number, and how upstream writes it.
#[derive(Clone, Debug)]
struct Stamp {
    seconds: i128,
    written: Written,
}

/// The upstream `block_timestamp` of a stamp, or `None` when upstream leaves
/// the field out.
fn upstream(stamp: &Stamp) -> Option<Value> {
    let seconds = stamp.seconds;
    let value = match &stamp.written {
        Written::Number => json!(seconds),
        Written::ZeroFraction => json!(seconds as f64),
        Written::Digits => json!(seconds.to_string()),
        Written::DotZero => json!(format!("{seconds}.0")),
        Written::HalfNumber => json!(seconds as f64 + 0.5),
        Written::HalfText => json!(format!("{seconds}.5")),
        Written::MinusZero => json!(-0.0),
        Written::Null => Value::Null,
        Written::NotANumber(value) => value.clone(),
        Written::Absent => return None,
    };

    Some(value)
}

/// The whole count of seconds that a value writes, if it writes one: a JSON
/// number with no fraction, or ASCII digits as text, with or without one `.0`
/// ending. Text with a `-` is never a count in the range, so it is not read.
fn whole_count(value: &Value) -> Option<i128> {
    match value {
        Value::Number(number) => {
            let float = number.as_f64()?;
            (float.fract() == 0.0).then_some(float as i128)
        }
        Value::String(text) => {
            let digits = text.strip_suffix(".0").unwrap_or(text);
            let all_digits = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
            all_digits.then(|| digits.parse().unwrap_or(i128::MAX))
        }
        _ => None,
    }
}

/// That second in UTC, as YYYY-MM-DDTHH:MM:SS.000Z. The day comes from
/// chrono's calendar, and the rest is written here.
fn utc(seconds: i128) -> String {
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).expect("the epoch");
    let day = epoch + Days::new((seconds / 86_400) as u64);
    let second = seconds % 86_400;

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z",
        day.year(),
        day.month(),
        day.day(),
        second / 3_600,
        second / 60 % 60,
        second % 60,
    )
}

/// `fields` with the value as `block_timestamp`, or without that field.
fn stamped(mut fields: Value, value: &Option<Value>) -> Value {
    if let Some(value) = value {
        fields["block_timestamp"] = value.clone();
    }

    fields
}

/// An upstream record with the value, and with one transfer that has the
/// value too when `moved` is set.
fn upstream_record(value: &Option<Value>, moved: bool) -> Record {
    let mut fields = json!({ "transaction_hash": ETHSCRIPTION });
    if moved {
        let transfer = json!({
            "ethscription_transaction_hash": ETHSCRIPTION,
            "transaction_hash": TRANSFER,
        });
        fields["ethscription_transfers"] = json!([stamped(transfer, value)]);
    }

    let raw: RawEthscription = from_value(stamped(fields, value)).expect("an upstream record");
    Record::from(raw)
}

/// The runtime and the client of every pulse history. A client loads the TLS
/// roots when it is built, which takes longer than the rest of a history.
fn pulse_client() -> &'static (Runtime, Client) {
    static PULSE: OnceLock<(Runtime, Client)> = OnceLock::new();
    PULSE.get_or_init(|| {
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        (runtime, Client::new(None))
    })
}

/// Answer one request with `body`.
fn serve(listener: TcpListener, body: &str) {
    let Ok((mut stream, _)) = listener.accept() else {
        return;
    };
    let mut head = Vec::new();
    let mut buffer = [0_u8; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => head.extend_from_slice(&buffer[..read]),
        }
    }

    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

/// The `block_datetime` of the one event that a local stub serves to
/// `fetch_recent_pulse`.
fn pulse_datetime(value: Value) -> Option<String> {
    let event = json!({
        "block_blockhash": "0xb1",
        "block_number": 5,
        "block_timestamp": value,
        "ethscription_transaction_hash": ETHSCRIPTION,
        "from_address": "0xa",
        "to_address": "0xb",
        "transaction_hash": TRANSFER,
        "transaction_index": 1,
        "transfer_index": 0,
    });
    let body = json!({ "result": [event] }).to_string();
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let address = listener.local_addr().expect("a local address");
    let stub = thread::spawn(move || serve(listener, &body));

    let (runtime, client) = pulse_client();
    let client = Client {
        api_url: format!("http://{address}"),
        ..client.clone()
    };
    let pulse = runtime.block_on(client.fetch_recent_pulse(PulseQuery::default()));

    // A request that never reached the stub leaves it waiting, and this
    // connection ends the wait.
    let _ = TcpStream::connect(address);
    stub.join().expect("the stub");

    let event = pulse.ok()?.result.into_iter().next()?;
    Some(event.block_datetime)
}

fn entered(states: &[(&str, bool)]) -> Vec<String> {
    states
        .iter()
        .filter(|(_, entered)| *entered)
        .map(|(state, _)| state.to_string())
        .collect()
}

struct Datetimes;

impl Oracle for Datetimes {
    type History = Stamp;
    type Expected = String;

    /// Whole seconds: the second of a whole count in the range. No datetime:
    /// "" for every other value.
    fn model(&self, stamp: &Stamp, _trace: &Trace) -> String {
        let count = upstream(stamp).as_ref().and_then(whole_count);
        match count {
            Some(seconds @ 0..=LAST_SECOND_OF_9999) => utc(seconds),
            _ => String::new(),
        }
    }

    /// The records go in as upstream JSON, as the client reads them, and the
    /// pulse event goes over HTTP, as upstream sends it.
    fn driver(&self, stamp: &Stamp, observe: &mut Observer) {
        let value = upstream(stamp);

        let record = upstream_record(&value, false);
        observe.observe("record", record.normalized.block_datetime.clone());
        observe.observe("numbers", record.numbers().block_datetime);
        observe.observe("owners", record.owners().latest_transfer_datetime);

        let moved = upstream_record(&value, true);
        let transfer = moved.transfers().into_iter().next();
        observe.observe("transfer", transfer.map(|transfer| transfer.block_datetime));
        observe.observe(
            "owners after a transfer",
            moved.owners().latest_transfer_datetime,
        );

        if let Some(value) = value {
            observe.observe("pulse", pulse_datetime(value));
        }
    }

    fn check(&self, stamp: &Stamp, trace: &Trace, owed: &String) -> Verdict {
        let law = match owed.is_empty() {
            true => NO_DATETIME,
            false => WHOLE_SECONDS,
        };
        let pulse = upstream(stamp).map(|_| owed);

        differs("record", law, trace.first("record"), Some(owed))
            .and(|| differs("numbers", law, trace.first("numbers"), Some(owed)))
            .and(|| differs("owners", law, trace.first("owners"), Some(owed)))
            .and(|| differs("transfer", law, trace.first("transfer"), Some(owed)))
            .and(|| {
                let observed = trace.first("owners after a transfer");
                differs("owners after a transfer", law, observed, Some(owed))
            })
            .and(|| differs("pulse", law, trace.first("pulse"), pulse))
    }

    fn reached(&self, stamp: &Stamp, _trace: &Trace, _owed: &String) -> Vec<String> {
        let written = &stamp.written;
        let seconds = stamp.seconds;
        let first = first_second_of_chrono();
        let last = last_second_of_chrono();
        let in_range = (0..=LAST_SECOND_OF_9999).contains(&seconds);
        let whole = matches!(
            written,
            Written::Number | Written::ZeroFraction | Written::Digits | Written::DotZero
        );

        entered(&[
            (
                A_WHOLE_NUMBER,
                in_range && matches!(written, Written::Number),
            ),
            (
                A_ZERO_FRACTION,
                in_range && matches!(written, Written::ZeroFraction),
            ),
            (MINUS_ZERO, matches!(written, Written::MinusZero)),
            (DIGITS, in_range && matches!(written, Written::Digits)),
            (DOT_ZERO, in_range && matches!(written, Written::DotZero)),
            (
                A_FRACTION,
                in_range && matches!(written, Written::HalfNumber | Written::HalfText),
            ),
            (NO_VALUE, matches!(written, Written::Absent | Written::Null)),
            (NOT_A_NUMBER, matches!(written, Written::NotANumber(_))),
            (BEFORE_1970, whole && (first..0).contains(&seconds)),
            (
                AFTER_9999,
                whole && (LAST_SECOND_OF_9999 + 1..=last).contains(&seconds),
            ),
            (BEFORE_CHRONO, whole && seconds < first),
            (PAST_CHRONO, whole && seconds > last),
            (THE_FIRST_SECOND, whole && seconds == 0),
            (THE_LAST_SECOND, whole && seconds == LAST_SECOND_OF_9999),
            (THE_LAST_SECOND_OF_1969, whole && seconds == -1),
            (
                THE_FIRST_SECOND_OF_10000,
                whole && seconds == LAST_SECOND_OF_9999 + 1,
            ),
        ])
    }
}

fn not_numbers() -> Vec<Value> {
    vec![
        json!(""),
        json!("abc"),
        json!("null"),
        json!("1700000000s"),
        json!("17OO"),
        json!("1700000000.0.0"),
        json!(true),
        json!([1_700_000_000]),
        json!({ "seconds": 1_700_000_000 }),
    ]
}

/// A count from the edges, the ends, the range, before 1970 or after 9999
/// inside the range of chrono, or past either end of chrono, written in one
/// of the ways upstream writes it, or another value.
fn stamps() -> impl Strategy<Value = Stamp> {
    let first = first_second_of_chrono();
    let last = last_second_of_chrono();
    let seconds = prop_oneof![
        2 => select(EDGES.to_vec()),
        1 => select(ends()),
        2 => 0..=LAST_SECOND_OF_9999,
        1 => first..0,
        1 => (LAST_SECOND_OF_9999 + 1)..=last,
        1 => i128::from(i64::MIN)..first,
        1 => (last + 1)..=i128::from(u64::MAX),
    ];
    let written = prop_oneof![
        3 => Just(Written::Number),
        2 => Just(Written::ZeroFraction),
        3 => Just(Written::Digits),
        3 => Just(Written::DotZero),
        1 => Just(Written::HalfNumber),
        1 => Just(Written::HalfText),
        1 => Just(Written::MinusZero),
        1 => Just(Written::Absent),
        1 => Just(Written::Null),
        2 => select(not_numbers()).prop_map(Written::NotANumber),
    ];

    (seconds, written).prop_map(|(seconds, written)| Stamp { seconds, written })
}

/// The count of the base, brought into the range.
fn writing(base: &Stamp, written: Written) -> Stamp {
    at(base.seconds.rem_euclid(LAST_SECOND_OF_9999 + 1), written)
}

/// A count of the base before 1970, from -1 to -253402300800, inside the
/// range of chrono.
fn before_1970(base: &Stamp, written: Written) -> Stamp {
    let seconds = -1 - base.seconds.rem_euclid(LAST_SECOND_OF_9999 + 1);
    at(seconds, written)
}

/// A count of the base after 9999, up to the end of chrono.
fn after_9999(base: &Stamp, written: Written) -> Stamp {
    let after = last_second_of_chrono() - LAST_SECOND_OF_9999;
    let seconds = LAST_SECOND_OF_9999 + 1 + base.seconds.rem_euclid(after);
    at(seconds, written)
}

/// A count of the base before the range of chrono.
fn before_chrono(base: &Stamp, written: Written) -> Stamp {
    let seconds = first_second_of_chrono() - 1 - base.seconds.rem_euclid(1_000);
    at(seconds, written)
}

/// A count of the base past the range of chrono.
fn past_chrono(base: &Stamp, written: Written) -> Stamp {
    let seconds = last_second_of_chrono() + 1 + base.seconds.rem_euclid(1_000);
    at(seconds, written)
}

fn at(seconds: i128, written: Written) -> Stamp {
    Stamp { seconds, written }
}

oracle_property!(
    datetime_form,
    Property {
        id: "datetime-form",
        law: Law {
            statement: "For every upstream block_timestamp that is a whole count of seconds from 0 to 253402300799, as a JSON number with no fraction or as ASCII digits with or without one `.0` ending, block_datetime of a record, of Record::numbers, of a transfer, and of the pulse feed, and latest_transfer_datetime of Record::owners, are that second in UTC as YYYY-MM-DDTHH:MM:SS.000Z. For every other value, no field, null, empty text, text that is not digits, a bool, a list, an object, a fraction, a negative count, or a count past 253402300799, each of them is the empty string",
            authority: "Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: every datetime of the SDK is UTC in the form YYYY-MM-DDTHH:MM:SS.000Z, and a timestamp that is not a whole count of seconds gives an empty string; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: a block timestamp is a whole count of seconds from 0 to 253402300799, the last second of year 9999; any other value gives an empty string",
            limits: "counts below -9223372036854775808 and past 18446744073709551615, where the integers of a JSON number end, are not generated; neither is text with a plus sign, a minus sign before a count of zero such as \"-0\", leading zeros, white space, an exponent, digits of another script, or more than one zero after the point; the pulse feed is observed only for a present value, because an event without block_timestamp fails the whole response; the record and its transfer carry the same value, so it says nothing about which one latest_transfer_datetime reads",
        },
        owns: &[
            "src/normalize.rs#timestamp_to_datetime",
            "src/normalize.rs#strip_trailing_dot_zero",
        ],
        oracle: Datetimes,
        histories: Histories::generated(stamps())
            .fixed_seeds(&[1, 2])
            .state(A_WHOLE_NUMBER)
            .state(A_ZERO_FRACTION)
            .state(MINUS_ZERO)
            .state(DIGITS)
            .state(DOT_ZERO)
            .state(A_FRACTION)
            .state(NO_VALUE)
            .state(NOT_A_NUMBER)
            .state(BEFORE_1970)
            .state(AFTER_9999)
            .state(BEFORE_CHRONO)
            .state(PAST_CHRONO)
            .state(THE_FIRST_SECOND)
            .state(THE_LAST_SECOND)
            .state(THE_LAST_SECOND_OF_1969)
            .state(THE_FIRST_SECOND_OF_10000)
            .constructed("a whole number", &[A_WHOLE_NUMBER], |base| {
                writing(base, Written::Number)
            })
            .constructed("a whole number with .0", &[A_ZERO_FRACTION], |base| {
                writing(base, Written::ZeroFraction)
            })
            .constructed("minus zero", &[MINUS_ZERO], |base| {
                writing(base, Written::MinusZero)
            })
            .constructed("digits", &[DIGITS], |base| writing(base, Written::Digits))
            .constructed("digits with .0", &[DOT_ZERO], |base| {
                writing(base, Written::DotZero)
            })
            .constructed("half a second as a number", &[A_FRACTION], |base| {
                writing(base, Written::HalfNumber)
            })
            .constructed("half a second as text", &[A_FRACTION], |base| {
                writing(base, Written::HalfText)
            })
            .constructed("no field", &[NO_VALUE], |base| writing(base, Written::Absent))
            .constructed("null", &[NO_VALUE], |base| writing(base, Written::Null))
            .constructed("a count with a unit", &[NOT_A_NUMBER], |base| {
                let text = format!("{}s", base.seconds);
                writing(base, Written::NotANumber(json!(text)))
            })
            .constructed("empty text", &[NOT_A_NUMBER], |base| {
                writing(base, Written::NotANumber(json!("")))
            })
            .constructed("a negative number", &[BEFORE_1970], |base| {
                before_1970(base, Written::Number)
            })
            .constructed("negative digits", &[BEFORE_1970], |base| {
                before_1970(base, Written::Digits)
            })
            .constructed("a number after 9999", &[AFTER_9999], |base| {
                after_9999(base, Written::Number)
            })
            .constructed("digits after 9999", &[AFTER_9999], |base| {
                after_9999(base, Written::Digits)
            })
            .constructed("a number before chrono", &[BEFORE_CHRONO], |base| {
                before_chrono(base, Written::Number)
            })
            .constructed("digits before chrono", &[BEFORE_CHRONO], |base| {
                before_chrono(base, Written::Digits)
            })
            .constructed("digits past chrono", &[PAST_CHRONO], |base| {
                past_chrono(base, Written::Digits)
            })
            .constructed("a number past chrono", &[PAST_CHRONO], |base| {
                past_chrono(base, Written::Number)
            })
            .constructed("the first second with .0", &[THE_FIRST_SECOND, DOT_ZERO], |_| {
                at(0, Written::DotZero)
            })
            .constructed(
                "the last second of 9999",
                &[THE_LAST_SECOND, A_WHOLE_NUMBER],
                |_| at(LAST_SECOND_OF_9999, Written::Number),
            )
            .constructed(
                "the last second of 1969 as digits",
                &[THE_LAST_SECOND_OF_1969, BEFORE_1970],
                |_| at(-1, Written::Digits),
            )
            .constructed(
                "the first second of 10000",
                &[THE_FIRST_SECOND_OF_10000, AFTER_9999],
                |_| at(LAST_SECOND_OF_9999 + 1, Written::Number),
            )
            .fixed(
                "-62167219201",
                at(-62_167_219_201, Written::Number),
                &[BEFORE_1970],
            )
            .fixed(
                "1700000000",
                at(1_700_000_000, Written::Number),
                &[A_WHOLE_NUMBER],
            )
            .fixed(
                "\"1700000000.0\"",
                at(1_700_000_000, Written::DotZero),
                &[DOT_ZERO],
            )
            .fixed(
                "1700000000.5",
                at(1_700_000_000, Written::HalfNumber),
                &[A_FRACTION],
            ),
        work: None,
    }
    .calibrate_trace(
        "the offset form of the pulse feed",
        WHOLE_SECONDS,
        HistoryRef::Fixed("1700000000"),
        |trace, _| trace.replace("pulse", "2023-11-14T22:13:20+00:00"),
    )
    .calibrate_trace(
        "the first second for digits with .0",
        WHOLE_SECONDS,
        HistoryRef::Fixed("\"1700000000.0\""),
        |trace, _| trace.replace("record", THE_EPOCH),
    )
    .calibrate_trace(
        "no pulse datetime for digits with .0",
        WHOLE_SECONDS,
        HistoryRef::Fixed("\"1700000000.0\""),
        |trace, _| trace.replace("pulse", ""),
    )
    .calibrate_trace(
        "an empty datetime for digits",
        WHOLE_SECONDS,
        HistoryRef::Constructed("digits"),
        |trace, _| trace.replace("numbers", ""),
    )
    .calibrate_trace(
        "the first second for a fraction",
        NO_DATETIME,
        HistoryRef::Fixed("1700000000.5"),
        |trace, _| trace.replace("transfer", THE_EPOCH),
    )
    .calibrate_trace(
        "the first second for no field",
        NO_DATETIME,
        HistoryRef::Constructed("no field"),
        |trace, _| trace.replace("owners", THE_EPOCH),
    )
    .calibrate_trace(
        "a text for a count with a unit",
        NO_DATETIME,
        HistoryRef::Constructed("a count with a unit"),
        |trace, _| trace.replace("owners after a transfer", "xyzzy"),
    )
    .calibrate_trace(
        "the year +10000 for the first second after 9999",
        NO_DATETIME,
        HistoryRef::Constructed("the first second of 10000"),
        |trace, _| trace.replace("record", "+10000-01-01T00:00:00.000Z"),
    )
    .calibrate_trace(
        "the year -0001 for a count before the year 0",
        NO_DATETIME,
        HistoryRef::Fixed("-62167219201"),
        |trace, _| trace.replace("pulse", "-0001-12-31T23:59:59.000Z"),
    )
    .calibrate_trace(
        "a second of 1969 for negative digits",
        NO_DATETIME,
        HistoryRef::Constructed("the last second of 1969 as digits"),
        |trace, _| trace.replace("numbers", "1969-12-31T23:59:59.000Z"),
    )
);
