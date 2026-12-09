//! This oracle owns the cost that `cost_breakdown` returns for an amount of
//! gas and a gas price: the cost in wei, in ETH, and in USD. It owns that
//! function in `src/fetcher.rs` and the number formatter it reaches.
//!
//! ```text
//! cost_breakdown(21_200, 2.0, 3000.0).wei              // "42400000000000", gas times 2,000,000,000 wei
//! cost_breakdown(21_200, 0.123456789123, 3000.0).wei   // "2617283926800", with the price as 123,456,789 wei
//! cost_breakdown(21_200, 2.0, 3000.0).eth              // "0.0000424", the wei divided by 10^18
//! cost_breakdown(21_200, 2.0, 3000.0).usd              // "0.1272", the ETH times the price of one ETH
//! ```
//!
//! A gas price of 2 gwei gives a cost in whole wei. So what does a price of
//! 0.123456789123 gwei give? The price feed has more digits than a wei has. A
//! product of floats keeps them, and the cost is then `2617283929407.6`, a
//! count of wei with a fraction. No transaction can pay such an amount.
//!
//! Two parts decide the result. The price in wei is the gwei price times
//! 10^9, as the nearest whole number: the chain takes a gas price in whole
//! wei. The cost is the gas times that price, in whole wei.
//!
//! Whole wei. For every amount of gas and every gas price, `wei` is the gas
//! times the price in whole wei, written as a whole number with every digit.
//! Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: a cost
//! in wei with a fraction is a bug.
//!
//! Same cost. For every amount of gas, gas price, and ETH price, `eth` is the
//! cost in wei divided by 10^18, and `usd` is that amount times the ETH
//! price. Both are decimal numbers with at most 12 digits after the point.
//! The doc comment of `fmt_num` states the 12 digits, and the type
//! `CostBreakdown` names the three units.
//!
//! The model reads only the history. It holds the price as a whole count of
//! wei and the digits below one wei, so the price in wei is known without a
//! float, and the cost is a product of whole numbers. The histories hold
//! prices from zero to 10,000 gwei, with and without digits below one wei,
//! and every amount of gas that a `u64` holds. The driver writes the price as
//! decimal text and parses it, as `estimate_data_cost` does with the price of
//! the feed. The check compares `wei` exactly. It compares `eth` and `usd`
//! as numbers, and accepts a difference of half a unit in the twelfth digit
//! and of one part in 10^9.
//!
//! The oracle does not establish the following. The digits below one wei are
//! never near one half, because a float cannot hold that boundary exactly. A
//! gas price that is negative, not a number, or above 10,000 gwei has no law.
//! `estimate_data_cost` and the prices of the feed have no law here.

use ethscriptions_sdk::fetcher::cost_breakdown;
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, differs,
    oracle_property, violation,
};

const WHOLE_WEI: &str = "whole wei";
const SAME_COST: &str = "same cost";

const A_PRICE_ROUNDED_DOWN: &str = "digits below one wei that round down";
const A_PRICE_ROUNDED_UP: &str = "digits below one wei that round up";
const A_FREE_TRANSACTION: &str = "a price of zero";
const NO_GAS: &str = "no gas";
const A_LARGE_COST: &str = "a cost that a float does not hold";

const WEI_PER_GWEI: u64 = 1_000_000_000;
const WEI_PER_ETH: f64 = 1_000_000_000_000_000_000.0;
/// The largest whole number that every float below it holds exactly.
const FLOAT_LIMIT: u128 = 1 << 53;

/// One call of `cost_breakdown`. The gas price is `price_wei` whole wei and
/// then the digits `below_wei`, and the ETH price is in cents.
#[derive(Clone, Debug)]
struct Priced {
    gas: u64,
    price_wei: u64,
    below_wei: &'static str,
    eth_price_cents: u32,
}

/// The gas price as the feed writes it: gwei as decimal text.
fn gwei_text(priced: &Priced) -> String {
    let whole = priced.price_wei / WEI_PER_GWEI;
    let fraction = priced.price_wei % WEI_PER_GWEI;

    format!("{whole}.{fraction:09}{}", priced.below_wei)
}

fn rounds_up(priced: &Priced) -> bool {
    priced.below_wei.starts_with(['5', '6', '7', '8', '9'])
}

/// Whole wei: the gas times the price in whole wei.
fn cost_wei(priced: &Priced) -> u128 {
    let price = u128::from(priced.price_wei) + u128::from(rounds_up(priced));
    u128::from(priced.gas) * price
}

fn eth_price(priced: &Priced) -> f64 {
    f64::from(priced.eth_price_cents) / 100.0
}

struct Cost;

impl Oracle for Cost {
    type History = Priced;
    type Expected = u128;

    fn model(&self, priced: &Priced, _trace: &Trace) -> u128 {
        cost_wei(priced)
    }

    fn driver(&self, priced: &Priced, observe: &mut Observer) {
        let gas_price_gwei: f64 = gwei_text(priced).parse().expect("a decimal number");
        let cost = cost_breakdown(priced.gas, gas_price_gwei, eth_price(priced));
        observe.observe("wei", cost.wei);
        observe.observe("eth", cost.eth);
        observe.observe("usd", cost.usd);
    }

    fn check(&self, priced: &Priced, trace: &Trace, wei: &u128) -> Verdict {
        let eth = *wei as f64 / WEI_PER_ETH;

        differs("wei", WHOLE_WEI, trace.first("wei"), Some(wei.to_string()))
            .and(|| near("eth", trace, eth))
            .and(|| near("usd", trace, eth * eth_price(priced)))
    }

    fn reached(&self, priced: &Priced, _trace: &Trace, wei: &u128) -> Vec<String> {
        let below = !priced.below_wei.is_empty();
        let states = [
            (A_PRICE_ROUNDED_DOWN, below && !rounds_up(priced)),
            (A_PRICE_ROUNDED_UP, below && rounds_up(priced)),
            (
                A_FREE_TRANSACTION,
                priced.price_wei == 0 && !rounds_up(priced),
            ),
            (NO_GAS, priced.gas == 0),
            (A_LARGE_COST, *wei > FLOAT_LIMIT && *wei % 2 == 1),
        ];

        states
            .iter()
            .filter(|(_, entered)| *entered)
            .map(|(state, _)| state.to_string())
            .collect()
    }
}

/// Same cost: the text at `checkpoint` is a decimal number with at most 12
/// digits after the point, and it is `owed` within half a unit of the twelfth
/// digit and one part in 10^9.
fn near(checkpoint: &str, trace: &Trace, owed: f64) -> Verdict {
    let Some(text) = trace.first(checkpoint).and_then(|value| value.as_str()) else {
        return violation(checkpoint, SAME_COST, "the amount is not text");
    };
    let digits = text
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let plain = text
        .chars()
        .all(|character| character.is_ascii_digit() || character == '.');
    let Ok(amount) = text.parse::<f64>() else {
        let difference = format!("`{text}` is not a decimal number");
        return violation(checkpoint, SAME_COST, &difference);
    };
    if !plain || digits > 12 {
        let difference =
            format!("`{text}` is not a decimal number with at most 12 digits after the point");
        return violation(checkpoint, SAME_COST, &difference);
    }
    if (amount - owed).abs() > 0.5e-12 + owed * 1e-9 {
        let difference = format!("the amount is {text}, and the owed amount is {owed}");
        return violation(checkpoint, SAME_COST, &difference);
    }

    Verdict::Pass
}

/// Gas of a transfer with calldata in half of the histories, and any `u64`
/// in the rest. Prices up to 200 gwei in half of them, and up to 10,000 gwei
/// in the rest. The digits below one wei are never near one half.
fn priced() -> impl Strategy<Value = Priced> {
    let gas = prop_oneof![21_000_u64..=5_000_000, any::<u64>()];
    let prices = prop_oneof![0_u64..=200 * WEI_PER_GWEI, 0_u64..=10_000 * WEI_PER_GWEI,];
    let below = select(vec!["", "", "123", "4", "6", "877"]);

    (gas, prices, below, 0_u32..=10_000_000).prop_map(
        |(gas, price_wei, below_wei, eth_price_cents)| Priced {
            gas,
            price_wei,
            below_wei,
            eth_price_cents,
        },
    )
}

/// The base with a price and an ETH price that are not zero.
fn paid(base: &Priced) -> Priced {
    Priced {
        gas: base.gas.max(21_000),
        price_wei: base.price_wei.max(1),
        eth_price_cents: base.eth_price_cents.max(1) + 100,
        ..base.clone()
    }
}

oracle_property!(
    cost_breakdown_units,
    Property {
        id: "cost-breakdown",
        law: Law {
            statement: "For every amount of gas and every gas price, cost_breakdown returns as `wei` the gas times the price in whole wei, where the price in whole wei is the gwei price times 10^9 as the nearest whole number, written as a whole number with every digit. `eth` is that cost divided by 10^18, and `usd` is that amount times the ETH price, each as a decimal number with at most 12 digits after the point",
            authority: "src/types.rs, the type CostBreakdown, and src/fetcher.rs, the doc comment of fmt_num; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: a cost in wei with a fraction is a bug",
            limits: "gas prices from zero to 10,000 gwei, whose digits below one wei are never near one half; ETH prices up to 100,000 USD; `eth` and `usd` are compared within half a unit of the twelfth digit and one part in 10^9; it says nothing about estimate_data_cost",
        },
        owns: &["src/fetcher.rs#cost_breakdown"],
        oracle: Cost,
        histories: Histories::generated(priced())
            .fixed_seeds(&[1, 2])
            .state(A_PRICE_ROUNDED_DOWN)
            .state(A_PRICE_ROUNDED_UP)
            .state(A_FREE_TRANSACTION)
            .state(NO_GAS)
            .state(A_LARGE_COST)
            .constructed("a price of 0.123456789123 gwei", &[A_PRICE_ROUNDED_DOWN], |base| Priced {
                price_wei: 123_456_789,
                below_wei: "123",
                ..paid(base)
            })
            .constructed("a price that ends in 877", &[A_PRICE_ROUNDED_UP], |base| Priced {
                below_wei: "877",
                ..paid(base)
            })
            .constructed("a price of zero gwei", &[A_FREE_TRANSACTION], |base| Priced {
                price_wei: 0,
                below_wei: "",
                ..paid(base)
            })
            .constructed("gas of zero", &[NO_GAS], |base| Priced {
                gas: 0,
                ..paid(base)
            })
            .constructed("an odd cost above 2^53 wei", &[A_LARGE_COST], |base| Priced {
                gas: base.gas.max(1 << 41) | 1,
                price_wei: base.price_wei.max(1 << 13) | 1,
                below_wei: "",
                ..paid(base)
            }),
        work: None,
    }
    .calibrate_trace(
        "a fraction of a wei",
        WHOLE_WEI,
        HistoryRef::Constructed("a price of 0.123456789123 gwei"),
        |trace, priced| trace.replace("wei", format!("{}.6", cost_wei(priced))),
    )
    .calibrate_trace(
        "the digits below one wei cut off",
        WHOLE_WEI,
        HistoryRef::Constructed("a price that ends in 877"),
        |trace, priced| {
            let cut = u128::from(priced.gas) * u128::from(priced.price_wei);
            trace.replace("wei", cut.to_string())
        },
    )
    .calibrate_trace(
        "the cost as a float",
        WHOLE_WEI,
        HistoryRef::Constructed("an odd cost above 2^53 wei"),
        |trace, priced| trace.replace("wei", format!("{:.0}", cost_wei(priced) as f64)),
    )
    .calibrate_trace(
        "the cost in gwei as ETH",
        SAME_COST,
        HistoryRef::Constructed("an odd cost above 2^53 wei"),
        |trace, priced| {
            let gwei = cost_wei(priced) as f64 / 1_000_000_000.0;
            trace.replace("eth", format!("{gwei:.0}"))
        },
    )
    .calibrate_trace(
        "the ETH amount as USD",
        SAME_COST,
        HistoryRef::Constructed("an odd cost above 2^53 wei"),
        |trace, _| {
            let eth = trace.first("eth")?.clone();
            trace.replace("usd", eth)
        },
    )
    .calibrate_trace(
        "an amount with an exponent",
        SAME_COST,
        HistoryRef::Constructed("a price of 0.123456789123 gwei"),
        |trace, priced| {
            let eth = cost_wei(priced) as f64 / WEI_PER_ETH;
            trace.replace("eth", format!("{eth:e}"))
        },
    )
);
