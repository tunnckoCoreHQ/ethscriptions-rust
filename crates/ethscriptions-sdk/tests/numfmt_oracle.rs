//! This oracle owns the text that `numfmt(number, delimiter)` returns for a
//! number written as text, checked on the returned `String`. It owns
//! `numfmt` in `src/normalize.rs`.
//!
//! ```text
//! numfmt("1234567", ",")   // "1,234,567", the whole part in groups of three from the right
//! numfmt("-123", ",")      // "-123", the sign as it is, with no delimiter after it
//! numfmt("1234.5", ",")    // "1,234.5", the fractional part as it is
//! numfmt("", ",")          // ""
//! ```
//!
//! `numfmt("1234", ",")` gives `"1,234"`, so what does `numfmt("-123", ",")`
//! give? A formatter that counts every character from the right takes the
//! sign for a fourth digit and writes `"-,123"`. It counts the point and the
//! digits after it too, and writes `"123,4.5"` for `"1234.5"`.
//!
//! A number has three parts. The sign is one `-` or `+` at the start. The
//! whole part is the digits before the point. The fractional part is the
//! point and the digits after it. Only the whole part gets delimiters.
//!
//! Digit groups. For every number and every delimiter, `numfmt` returns the
//! sign, then the digits of the whole part in groups of three from the right
//! with the delimiter between two groups, then the fractional part. The empty
//! text gives the empty text. Decision by Charlike Mike Reagent (GitHub
//! tunnckoCore), 2026-12-09: numfmt groups the digits of the whole part in
//! threes from the right, and keeps a sign and a fractional part as they
//! are. The first group holds one, two, or three digits, and no delimiter
//! comes before the first group or after the last. `Record::numbers` writes
//! `block_number_fmt` and `ethscription_number_fmt` with `numfmt`, so a
//! wrong group shows there as a wrong number.
//!
//! The model reads the three parts of the history and cuts the whole part
//! into groups of three from its end. Histories are the empty text and
//! numbers with no sign, `-`, or `+`, whole parts of 1 to 30 digits with
//! leading zeros, no fractional part or one of 1 to 6 digits, and delimiters
//! of up to three characters, the empty one, `.`, and a multi-byte one among
//! them. The constructed histories hold a sign before whole groups of three,
//! a fractional part after a short first group, and a delimiter of more than
//! one character. The driver records the returned text, and the check
//! compares it exactly.
//!
//! The oracle does not establish the following. A text that is not empty and
//! is not a number of this form has no law: a sign alone, a point without a
//! digit on each side, a second point or sign, an exponent, a space, or a
//! digit outside ASCII. That `Record::numbers` passes its two numbers with
//! `","` has no law here.

use ethscriptions_sdk::normalize::numfmt;
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, differs,
    oracle_property,
};

const DIGIT_GROUPS: &str = "digit groups";

const THE_EMPTY_TEXT: &str = "the empty text";
const A_SIGN_BEFORE_FULL_GROUPS: &str = "a sign before whole groups of three";
const A_FRACTION: &str = "a fractional part";
const A_SHORT_FIRST_GROUP: &str = "a first group of one or two digits";
const A_LONG_DELIMITER: &str = "a delimiter of more than one character";

/// One call: a number in its three parts, and a delimiter. The empty text
/// has no part.
#[derive(Clone, Debug)]
struct Number {
    sign: &'static str,
    whole: String,
    fraction: String,
    delimiter: String,
}

impl Number {
    fn text(&self) -> String {
        format!("{}{}{}", self.sign, self.whole, self.fraction)
    }
}

/// Digit groups: groups of three digits from the end of the whole part, so
/// the first group holds what is left.
fn grouped(whole: &str, delimiter: &str) -> String {
    let digits: Vec<char> = whole.chars().collect();
    let groups: Vec<String> = digits
        .rchunks(3)
        .rev()
        .map(|group| group.iter().collect())
        .collect();

    groups.join(delimiter)
}

struct DigitGroups;

impl Oracle for DigitGroups {
    type History = Number;
    type Expected = String;

    /// The sign, the grouped whole part, and the fractional part, in order.
    fn model(&self, number: &Number, _trace: &Trace) -> String {
        let whole = grouped(&number.whole, &number.delimiter);

        format!("{}{whole}{}", number.sign, number.fraction)
    }

    fn driver(&self, number: &Number, observe: &mut Observer) {
        observe.observe("formatted", numfmt(&number.text(), &number.delimiter));
    }

    fn check(&self, _number: &Number, trace: &Trace, formatted: &String) -> Verdict {
        let observed = trace.first("formatted");
        differs("formatted", DIGIT_GROUPS, observed, Some(formatted))
    }

    fn reached(&self, number: &Number, _trace: &Trace, _formatted: &String) -> Vec<String> {
        let digits = number.whole.len();
        let states = [
            (THE_EMPTY_TEXT, number.text().is_empty()),
            (
                A_SIGN_BEFORE_FULL_GROUPS,
                !number.sign.is_empty() && digits > 0 && digits.is_multiple_of(3),
            ),
            (A_FRACTION, !number.fraction.is_empty()),
            (A_SHORT_FIRST_GROUP, digits > 3 && !digits.is_multiple_of(3)),
            (
                A_LONG_DELIMITER,
                digits > 3 && number.delimiter.chars().count() > 1,
            ),
        ];

        states
            .iter()
            .filter(|(_, entered)| *entered)
            .map(|(state, _)| state.to_string())
            .collect()
    }
}

fn delimiters() -> impl Strategy<Value = String> {
    let common = select(vec!["", ",", ".", " ", "_", "'", "\u{202f}"]);

    prop_oneof![
        3 => common.prop_map(String::from),
        1 => ".{0,3}",
    ]
}

/// The empty text, or a number with or without a sign and a fractional part.
fn numbers() -> impl Strategy<Value = Number> {
    let sign = select(vec!["", "-", "+"]);
    let fraction = prop_oneof![Just(String::new()), "\\.[0-9]{1,6}"];
    let number = (sign, "[0-9]{1,30}", fraction, delimiters()).prop_map(
        |(sign, whole, fraction, delimiter)| Number {
            sign,
            whole,
            fraction,
            delimiter,
        },
    );
    let empty = delimiters().prop_map(|delimiter| Number {
        sign: "",
        whole: String::new(),
        fraction: String::new(),
        delimiter,
    });

    prop_oneof![9 => number, 1 => empty]
}

/// The whole part with zeros after it, until its count of digits leaves
/// `remainder` when divided by three and is above `least`.
fn padded(whole: &str, remainder: usize, least: usize) -> String {
    let mut padded = whole.to_string();
    while padded.len() % 3 != remainder || padded.len() <= least {
        padded.push('0');
    }

    padded
}

oracle_property!(
    numfmt_digit_groups,
    Property {
        id: "numfmt-digit-groups",
        law: Law {
            statement: "For every text that is empty, or that is an optional sign - or +, one or more ASCII digits, and an optional point with one or more digits, and every delimiter, numfmt returns the sign, then the digits before the point in groups of three from the right with the delimiter between two groups, then the point and the digits after it as they are; the empty text gives the empty text",
            authority: "Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: numfmt groups the digits of the whole part in threes from the right, and keeps a sign and a fractional part as they are; the doc comment of numfmt and the test test_numfmt in src/normalize.rs, which give \"1,234,567\" for \"1234567\" and \"\" for \"\"",
            limits: "a text that is not empty and not of that form has no law: a sign alone, a point without a digit on each side, a second point or sign, an exponent, a space, a digit outside ASCII; whole parts of at most 30 digits, fractional parts of at most 6 generated digits and 7 constructed ones, delimiters of at most 3 generated characters and 5 constructed ones; that Record::numbers passes block_number and ethscription_number with \",\" has no law here",
        },
        owns: &["src/normalize.rs#numfmt"],
        oracle: DigitGroups,
        histories: Histories::generated(numbers())
            .fixed_seeds(&[1, 2])
            .state(THE_EMPTY_TEXT)
            .state(A_SIGN_BEFORE_FULL_GROUPS)
            .state(A_FRACTION)
            .state(A_SHORT_FIRST_GROUP)
            .state(A_LONG_DELIMITER)
            .constructed("the empty text", &[THE_EMPTY_TEXT], |base| Number {
                sign: "",
                whole: String::new(),
                fraction: String::new(),
                ..base.clone()
            })
            .constructed(
                "a minus sign before whole groups",
                &[A_SIGN_BEFORE_FULL_GROUPS],
                |base| Number {
                    sign: "-",
                    whole: padded(&base.whole, 0, 2),
                    delimiter: ",".to_string(),
                    ..base.clone()
                },
            )
            .constructed(
                "a fraction after a first group of one digit",
                &[A_FRACTION, A_SHORT_FIRST_GROUP],
                |base| Number {
                    sign: "",
                    whole: padded(&base.whole, 1, 3),
                    fraction: format!(".{}5", base.fraction.trim_start_matches('.')),
                    delimiter: ",".to_string(),
                },
            )
            .constructed(
                "a plus sign, a fraction, and a delimiter of two characters",
                &[A_SIGN_BEFORE_FULL_GROUPS, A_FRACTION, A_LONG_DELIMITER],
                |base| Number {
                    sign: "+",
                    whole: padded(&base.whole, 0, 6),
                    fraction: ".25".to_string(),
                    delimiter: format!("{}\u{202f}'", base.delimiter),
                },
            )
            .constructed(
                "a first group of two digits and a delimiter of two characters",
                &[A_SHORT_FIRST_GROUP, A_LONG_DELIMITER],
                |base| Number {
                    whole: padded(&base.whole, 2, 6),
                    delimiter: format!("{}\u{202f}'", base.delimiter),
                    ..base.clone()
                },
            ),
        work: None,
    }
    .calibrate_trace(
        "the sign counted as a digit",
        DIGIT_GROUPS,
        HistoryRef::Constructed("a minus sign before whole groups"),
        |trace, number| {
            let clean = trace.first("formatted")?.as_str()?;
            let rest = clean.strip_prefix(number.sign)?;
            trace.replace("formatted", format!("{}{}{rest}", number.sign, number.delimiter))
        },
    )
    .calibrate_driver(
        "the fraction grouped with the digits",
        DIGIT_GROUPS,
        HistoryRef::Constructed("a fraction after a first group of one digit"),
        |number, observe| {
            let digits = format!("{}{}", number.whole, number.fraction);
            let formatted = format!("{}{}", number.sign, grouped(&digits, &number.delimiter));
            observe.observe("formatted", formatted);
        },
    )
    .calibrate_driver(
        "groups from the left",
        DIGIT_GROUPS,
        HistoryRef::Constructed("a first group of two digits and a delimiter of two characters"),
        |number, observe| {
            let digits: Vec<char> = number.whole.chars().collect();
            let groups: Vec<String> = digits
                .chunks(3)
                .map(|group| group.iter().collect())
                .collect();
            let whole = groups.join(&number.delimiter);
            observe.observe("formatted", format!("{}{whole}{}", number.sign, number.fraction));
        },
    )
);
