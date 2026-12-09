//! This oracle owns the fields and the values that `Record::select` returns
//! for a selection, the names that `FieldSelection::new` reads from its two
//! lists, the transfers that `normalize_transfers` returns and their order,
//! and the flag `has_transfers` of the default output. It owns those four
//! parts in `src/normalize.rs`, with `has_transfers` and `Record::transfers`.
//!
//! ```text
//! record.select(&FieldSelection::new(Some("block_number"), Some("creator"), false))
//!     // {"creator": "0x11..", "block_number": "19000000"}, the value of the default output
//! record.select(&FieldSelection::new(Some("current_owner"), None, false))
//!     // every field of the default output, and "current_owner" as upstream gave it
//! record.select(&FieldSelection::new(None, None, true))
//!     // the default output, and latest_transfer_hash and latest_transfer_block when a transfer exists
//! normalize_transfers(&transfers)
//!     // every transfer except the creation event, with the highest block, index, and log index first
//! record.normalized.has_transfers
//!     // true exactly when record.transfers() is not empty
//! ```
//!
//! The default output has `"block_number": "19000000"`, a string. So what does
//! `--only creator --with block_number` give? Upstream sends the number
//! `19000000`. A selection that looks in the upstream record first returns the
//! number, and then one field has two values, and the value depends on the
//! other fields that the caller asked for.
//!
//! Three parts decide the result. The default output is every normalized
//! field: `select` with no lists returns it, without `event_log_index`. The
//! list `only` keeps the named fields of the default output. The list `with`
//! adds fields: a field of the default output that `only` dropped,
//! `event_log_index`, a field of the upstream record, and the transfers under
//! the names `transfers` and `ethscription_transfers`.
//!
//! One value per field. For every record and every selection, a field of the
//! default output has the same value in the result as in the default output,
//! and `event_log_index` has its normalized value. The doc comment of
//! `Record::select` says that `only` keeps "fields from the normalized
//! output". Decision by Charlike Mike Reagent (GitHub tunnckoCore),
//! 2026-12-09: an upstream value for a field of the default output is a bug.
//!
//! Which fields. For every record and every selection, the result holds these
//! fields and no others: each field of the default output that `only` lists,
//! or all of them when `only` is empty; `event_log_index` only when `with`
//! names it and the record has one; each field of the default output that
//! `with` names; each field of the upstream record that `with` names and
//! upstream gives a value that is not `null`, with that value; the
//! transfers, newest first, under each of their two names that `with` names,
//! when upstream gives a list; and `latest_transfer_hash` and
//! `latest_transfer_block` of the newest transfer when `latest_transfer` is
//! set and a transfer exists. A name in a list is trimmed, and a name that no
//! record has adds nothing. The doc comments of `Record::select` and
//! `FieldSelection::new` and the `select` tests in `src/normalize.rs` state
//! these rules.
//!
//! Newest first. For every list of upstream transfers, `normalize_transfers`
//! returns every transfer except the creation event, which has the same
//! transaction hash as its ethscription. The order is by block number, then
//! transaction index, then log index, each compared as a number, with the
//! highest first. The doc comment of `normalize_transfers` states it. A caller
//! takes the first transfer as the latest, so a text comparison that puts
//! block 9 before block 10 names the wrong owner change.
//!
//! Has transfers. For every upstream record, `has_transfers` is true exactly
//! when `Record::transfers()` is not empty. Decision by Charlike Mike Reagent
//! (GitHub tunnckoCore), 2026-12-09: has_transfers is true exactly when the
//! record has a transfer other than its creation event, as
//! normalize_transfers defines it. So a transfer without an
//! `ethscription_transaction_hash` counts, and a list that holds only the
//! creation event does not. A caller that trusts `false` misses a transfer
//! that `--with transfers` shows.
//!
//! The first two laws are relations between runs: the driver records the
//! default output and the transfers of the same record, and the check
//! compares the selected result with them. The model reads the two lists of
//! the history, and the check reads the upstream record of the history for
//! the upstream fields. The third law has an exact model: it drops the
//! creation events of the history and sorts the rest. The fourth law reads
//! that model: the flag is true when it keeps a transfer. Its driver records
//! the flag and whether `Record::transfers()` is empty for one record, and
//! the check compares both with the model. Histories are upstream records
//! with each field present or absent, numbers as JSON numbers and as text,
//! lists of names from both records, with spaces and unknown names, and
//! transfers that name their ethscription with their own transaction hash,
//! with another hash, or not at all.
//!
//! The oracle does not establish the following. The values of the default
//! output other than `has_transfers` have no law here, so
//! `normalize_ethscription` is not owned. Two transfers never have the same
//! block, transaction index, and log index, and a transfer without a log
//! index is the only one of its transaction, because no rule orders the
//! others. Every transfer has a transaction hash, and its ethscription hash
//! is never empty text or `null`. Every number is a whole number below 20
//! million.

use std::collections::BTreeMap;

use ethscriptions_sdk::normalize::normalize_transfers;
use ethscriptions_sdk::types::{FieldSelection, RawEthscription, RawTransfer, Record};
use orckales_core::proptest::collection::{btree_map, btree_set, vec};
use orckales_core::proptest::option;
use orckales_core::proptest::prelude::*;
use orckales_core::proptest::sample::select;
use orckales_core::serde_json::{Map, Value, from_value, json, to_value};
use orckales_core::{
    Histories, HistoryRef, Law, Observer, Oracle, Property, Trace, Verdict, differs,
    oracle_property, violation,
};

const ONE_VALUE: &str = "one value per field";
const WHICH_FIELDS: &str = "which fields";
const NEWEST_FIRST: &str = "newest first";
const HAS_TRANSFERS: &str = "has transfers";

const A_CREATION_EVENT: &str = "a creation event";
const ONE_BLOCK: &str = "two transactions of one block";
const ONE_TRANSACTION: &str = "two events of one transaction";
const DIGIT_COUNTS: &str = "block numbers with different digit counts";
const NUMBERS_AS_TEXT: &str = "numbers as text";
const NO_TRANSFERS: &str = "no transfers";

const NO_LIST: &str = "a record without a list";
const UNLINKED_ONLY: &str = "transfers without an ethscription hash only";
const A_LINKED_TRANSFER: &str = "a transfer with another ethscription hash";

const NO_SELECTION: &str = "no selection";
const ONLY_SOME: &str = "only some fields";
const A_DROPPED_NUMBER: &str = "an upstream number that only dropped and with names";
const THE_LOG_INDEX_ASKED: &str = "the log index asked";
const THE_LOG_INDEX_HIDDEN: &str = "the log index not asked";
const AN_UPSTREAM_FIELD: &str = "an upstream field";
const A_FIELD_UPSTREAM_LACKS: &str = "a field that upstream does not give";
const TRANSFERS_ASKED: &str = "the transfers asked";
const TRANSFERS_ABSENT: &str = "the transfers asked of a record without a list";
const LATEST_OF_SOME: &str = "the latest of some transfers";
const LATEST_OF_NONE: &str = "the latest of no transfers";
const AN_UNKNOWN_NAME: &str = "an unknown name";
const SPACES: &str = "spaces around a name";

/// The fields of the upstream record, from `RawEthscription` in `src/types.rs`.
const UPSTREAM_FIELDS: [&str; 24] = [
    "attachment_content_type",
    "attachment_sha",
    "block_blockhash",
    "block_number",
    "block_timestamp",
    "content_sha",
    "content_uri",
    "creator",
    "current_owner",
    "esip6",
    "ethscription_number",
    "ethscription_transfers",
    "event_log_index",
    "gas_price",
    "gas_used",
    "initial_owner",
    "media_type",
    "mime_subtype",
    "mimetype",
    "previous_owner",
    "transaction_fee",
    "transaction_hash",
    "transaction_index",
    "value",
];
const NUMBER_FIELDS: [&str; 9] = [
    "block_number",
    "block_timestamp",
    "ethscription_number",
    "event_log_index",
    "gas_price",
    "gas_used",
    "transaction_fee",
    "transaction_index",
    "value",
];
const TEXT_FIELDS: [&str; 12] = [
    "attachment_content_type",
    "attachment_sha",
    "block_blockhash",
    "content_sha",
    "content_uri",
    "creator",
    "current_owner",
    "initial_owner",
    "media_type",
    "mime_subtype",
    "mimetype",
    "previous_owner",
];
const TRANSFER_NAMES: [&str; 2] = ["transfers", "ethscription_transfers"];

/// How a transfer names its ethscription: with the hash of its own
/// transaction, which makes it the creation event, with another hash, or not.
#[derive(Clone, Debug, PartialEq)]
enum Link {
    Creation,
    Other,
    Missing,
}

/// One upstream transfer. `tag` is its `from_address`, which no other transfer has.
#[derive(Clone, Debug)]
struct Transfer {
    tag: String,
    block: u64,
    transaction: u64,
    log: Option<u64>,
    link: Link,
    as_text: bool,
}

fn number(value: u64, as_text: bool) -> Value {
    match as_text {
        true => json!(value.to_string()),
        false => json!(value),
    }
}

fn upstream_transfer(transfer: &Transfer) -> Value {
    let hash = format!("0xb{}t{}", transfer.block, transfer.transaction);
    let mut upstream = Map::new();
    upstream.insert(
        "block_number".to_string(),
        number(transfer.block, transfer.as_text),
    );
    upstream.insert(
        "transaction_index".to_string(),
        number(transfer.transaction, transfer.as_text),
    );
    if let Some(log) = transfer.log {
        upstream.insert("event_log_index".to_string(), number(log, transfer.as_text));
    }
    match transfer.link {
        Link::Creation => upstream.insert("ethscription_transaction_hash".to_string(), json!(hash)),
        Link::Other => upstream.insert("ethscription_transaction_hash".to_string(), json!("0xe7")),
        Link::Missing => None,
    };
    upstream.insert("from_address".to_string(), json!(transfer.tag));
    upstream.insert("transaction_hash".to_string(), json!(hash));

    Value::Object(upstream)
}

/// Newest first: every transfer except the creation events, with the highest
/// block, transaction index, and log index first.
fn newest_first(transfers: &[Transfer]) -> Vec<&Transfer> {
    let mut kept: Vec<&Transfer> = transfers
        .iter()
        .filter(|transfer| transfer.link != Link::Creation)
        .collect();
    kept.sort_by_key(|transfer| {
        std::cmp::Reverse((transfer.block, transfer.transaction, transfer.log))
    });

    kept
}

fn tags(transfers: &[&Transfer]) -> Vec<String> {
    transfers
        .iter()
        .map(|transfer| transfer.tag.clone())
        .collect()
}

fn entered(states: &[(&str, bool)]) -> Vec<String> {
    states
        .iter()
        .filter(|(_, entered)| *entered)
        .map(|(state, _)| state.to_string())
        .collect()
}

struct Order;

impl Oracle for Order {
    type History = Vec<Transfer>;
    type Expected = Vec<String>;

    fn model(&self, transfers: &Vec<Transfer>, _trace: &Trace) -> Vec<String> {
        tags(&newest_first(transfers))
    }

    /// The transfers go in as upstream JSON, as the client reads them.
    fn driver(&self, transfers: &Vec<Transfer>, observe: &mut Observer) {
        let raw: Vec<RawTransfer> = transfers
            .iter()
            .map(|transfer| from_value(upstream_transfer(transfer)).expect("an upstream transfer"))
            .collect();
        let order: Vec<String> = normalize_transfers(&raw)
            .into_iter()
            .map(|transfer| transfer.from_address)
            .collect();
        observe.observe("order", order);
    }

    fn check(&self, _transfers: &Vec<Transfer>, trace: &Trace, order: &Vec<String>) -> Verdict {
        differs("order", NEWEST_FIRST, trace.first("order"), Some(order))
    }

    fn reached(
        &self,
        transfers: &Vec<Transfer>,
        _trace: &Trace,
        _order: &Vec<String>,
    ) -> Vec<String> {
        let kept = newest_first(transfers);
        let pairs = || kept.windows(2).map(|pair| (pair[0], pair[1]));
        let digits = |transfer: &Transfer| transfer.block.to_string().len();

        entered(&[
            (
                A_CREATION_EVENT,
                transfers
                    .iter()
                    .any(|transfer| transfer.link == Link::Creation),
            ),
            (
                ONE_BLOCK,
                pairs().any(|(a, b)| a.block == b.block && a.transaction != b.transaction),
            ),
            (
                ONE_TRANSACTION,
                pairs().any(|(a, b)| (a.block, a.transaction) == (b.block, b.transaction)),
            ),
            (DIGIT_COUNTS, pairs().any(|(a, b)| digits(a) != digits(b))),
            (
                NUMBERS_AS_TEXT,
                kept.iter().any(|transfer| transfer.as_text),
            ),
            (NO_TRANSFERS, kept.is_empty()),
        ])
    }
}

fn links() -> impl Strategy<Value = Link> {
    prop_oneof![
        1 => Just(Link::Creation),
        3 => Just(Link::Other),
        1 => Just(Link::Missing),
    ]
}

/// Up to five transactions, each with one transfer and no log index, or with
/// one to three events. Block numbers come from three ranges, so that some
/// transfers share a block and some blocks have another count of digits. The
/// list is in any order.
fn transfer_lists() -> impl Strategy<Value = Vec<Transfer>> {
    let blocks = prop_oneof![0_u64..=12, 95_u64..=105, 18_999_995_u64..=19_000_005];
    let logs = prop_oneof![Just(None), btree_set(0_u64..=12, 1..=3).prop_map(Some),];
    let details = vec((links(), any::<bool>()), 15);

    (btree_map((blocks, 0_u64..=12), logs, 0..=5), details)
        .prop_map(|(transactions, details)| {
            let places =
                transactions
                    .into_iter()
                    .flat_map(|((block, transaction), logs)| match logs {
                        None => vec![(block, transaction, None)],
                        Some(logs) => logs
                            .into_iter()
                            .map(|log| (block, transaction, Some(log)))
                            .collect(),
                    });

            places
                .zip(details)
                .enumerate()
                .map(
                    |(index, ((block, transaction, log), (link, as_text)))| Transfer {
                        tag: format!("0xf{index:02}"),
                        block,
                        transaction,
                        log,
                        link,
                        as_text,
                    },
                )
                .collect::<Vec<Transfer>>()
        })
        .prop_shuffle()
}

fn transfer(tag: &str, block: u64, transaction: u64, log: Option<u64>, link: Link) -> Transfer {
    Transfer {
        tag: tag.to_string(),
        block,
        transaction,
        log,
        link,
        as_text: true,
    }
}

/// The base without the transfers in the blocks of `added`, and then `added`,
/// so that no two transfers have the same place.
fn with_added(base: &[Transfer], added: Vec<Transfer>) -> Vec<Transfer> {
    let kept = base
        .iter()
        .filter(|transfer| added.iter().all(|other| other.block != transfer.block));

    kept.cloned().chain(added.clone()).collect()
}

fn three_blocks(base: &[Transfer]) -> Vec<Transfer> {
    with_added(
        base,
        vec![
            transfer("0xa0", 9, 0, None, Link::Other),
            transfer("0xa1", 100, 0, None, Link::Other),
            transfer("0xa2", 10, 0, None, Link::Other),
        ],
    )
}

fn three_events(base: &[Transfer]) -> Vec<Transfer> {
    with_added(
        base,
        vec![
            transfer("0xa0", 100, 5, Some(2), Link::Other),
            transfer("0xa1", 100, 5, Some(10), Link::Missing),
            transfer("0xa2", 100, 5, Some(7), Link::Other),
            transfer("0xa3", 100, 11, None, Link::Other),
        ],
    )
}

fn after_creation(base: &[Transfer]) -> Vec<Transfer> {
    with_added(
        base,
        vec![
            transfer("0xa0", 5, 1, Some(0), Link::Creation),
            transfer("0xa1", 5, 1, Some(1), Link::Other),
        ],
    )
}

fn creation_only(base: &[Transfer]) -> Vec<Transfer> {
    let creations = base
        .iter()
        .filter(|transfer| transfer.link == Link::Creation);
    let added = transfer("0xa0", 5, 1, None, Link::Creation);

    creations.cloned().chain([added]).collect()
}

/// The clean order with one tag moved or added by `edit`.
fn reorder(trace: &Trace, edit: impl FnOnce(&mut Vec<Value>)) -> Option<Trace> {
    let mut order = trace.first("order")?.as_array()?.clone();
    edit(&mut order);
    trace.replace("order", order)
}

oracle_property!(
    transfers_newest_first,
    Property {
        id: "transfers-newest-first",
        law: Law {
            statement: "For every list of upstream transfers, normalize_transfers returns every transfer except the creation event, which has the transaction hash of its ethscription, ordered by block number, then transaction index, then log index, each compared as a number, with the highest first",
            authority: "src/normalize.rs, the doc comment of normalize_transfers and the test test_normalize_transfers_sorts_and_flags",
            limits: "no two transfers have the same block, transaction index, and log index, and a transfer without a log index is the only one of its transaction; whole numbers below 20 million, as JSON numbers or as text; it says nothing about the other fields of a transfer",
        },
        owns: &["src/normalize.rs#normalize_transfers"],
        oracle: Order,
        histories: Histories::generated(transfer_lists())
            .fixed_seeds(&[1, 2])
            .state(A_CREATION_EVENT)
            .state(ONE_BLOCK)
            .state(ONE_TRANSACTION)
            .state(DIGIT_COUNTS)
            .state(NUMBERS_AS_TEXT)
            .state(NO_TRANSFERS)
            .constructed(
                "blocks 9, 100, and 10 as text",
                &[DIGIT_COUNTS, NUMBERS_AS_TEXT],
                |base| three_blocks(base),
            )
            .constructed(
                "three events of one transaction and another transaction of its block",
                &[ONE_TRANSACTION, ONE_BLOCK],
                |base| three_events(base),
            )
            .constructed(
                "a transfer in the transaction of the creation",
                &[A_CREATION_EVENT],
                |base| after_creation(base),
            )
            .constructed(
                "creation events only",
                &[A_CREATION_EVENT, NO_TRANSFERS],
                |base| creation_only(base),
            )
            .constructed("an empty list", &[NO_TRANSFERS], |_| Vec::new()),
        work: None,
    }
    .calibrate_trace(
        "oldest first",
        NEWEST_FIRST,
        HistoryRef::Constructed("blocks 9, 100, and 10 as text"),
        |trace, _| reorder(trace, |order| order.reverse()),
    )
    .calibrate_trace(
        "block numbers compared as text",
        NEWEST_FIRST,
        HistoryRef::Constructed("blocks 9, 100, and 10 as text"),
        |trace, _| {
            reorder(trace, |order| {
                let nine = order.iter().position(|tag| tag == "0xa0");
                let hundred = order.iter().position(|tag| tag == "0xa1");
                if let (Some(nine), Some(hundred)) = (nine, hundred) {
                    let moved = order.remove(nine);
                    order.insert(hundred, moved);
                }
            })
        },
    )
    .calibrate_trace(
        "the log index not compared",
        NEWEST_FIRST,
        HistoryRef::Constructed("three events of one transaction and another transaction of its block"),
        |trace, _| {
            reorder(trace, |order| {
                let ten = order.iter().position(|tag| tag == "0xa1");
                let seven = order.iter().position(|tag| tag == "0xa2");
                if let (Some(ten), Some(seven)) = (ten, seven) {
                    order.swap(ten, seven);
                }
            })
        },
    )
    .calibrate_trace(
        "the creation event kept",
        NEWEST_FIRST,
        HistoryRef::Constructed("a transfer in the transaction of the creation"),
        |trace, _| {
            reorder(trace, |order| {
                let after = order.iter().position(|tag| tag == "0xa1").map_or(0, |at| at + 1);
                order.insert(after, json!("0xa0"));
            })
        },
    )
);

/// The record that the client reads: a transaction hash, and the list of
/// transfers when upstream gives one.
fn record_of(transfers: &Option<Vec<Transfer>>) -> Record {
    let mut upstream = Map::new();
    upstream.insert("transaction_hash".to_string(), json!("0xe7"));
    if let Some(transfers) = transfers {
        let list: Vec<Value> = transfers.iter().map(upstream_transfer).collect();
        upstream.insert("ethscription_transfers".to_string(), Value::Array(list));
    }
    let raw: RawEthscription = from_value(Value::Object(upstream)).expect("an upstream record");

    Record::from(raw)
}

struct Flag;

impl Oracle for Flag {
    type History = Option<Vec<Transfer>>;
    type Expected = bool;

    /// Has transfers: the record has a transfer when newest first keeps one.
    fn model(&self, transfers: &Option<Vec<Transfer>>, _trace: &Trace) -> bool {
        transfers
            .as_deref()
            .is_some_and(|transfers| !newest_first(transfers).is_empty())
    }

    /// The flag and the transfers come from one record, as a caller reads them.
    fn driver(&self, transfers: &Option<Vec<Transfer>>, observe: &mut Observer) {
        let record = record_of(transfers);
        observe.observe("has_transfers", record.normalized.has_transfers);
        observe.observe("any transfer", !record.transfers().is_empty());
    }

    fn check(&self, _transfers: &Option<Vec<Transfer>>, trace: &Trace, kept: &bool) -> Verdict {
        let flag = trace.first("has_transfers");
        let any = trace.first("any transfer");

        differs("has_transfers", HAS_TRANSFERS, flag, Some(kept))
            .and(|| differs("any transfer", HAS_TRANSFERS, any, Some(kept)))
    }

    fn reached(
        &self,
        transfers: &Option<Vec<Transfer>>,
        _trace: &Trace,
        _kept: &bool,
    ) -> Vec<String> {
        let Some(transfers) = transfers else {
            return vec![NO_LIST.to_string()];
        };
        let kept = newest_first(transfers);
        let any = |link: Link| transfers.iter().any(|transfer| transfer.link == link);

        entered(&[
            (A_CREATION_EVENT, any(Link::Creation)),
            (NO_TRANSFERS, kept.is_empty()),
            (
                UNLINKED_ONLY,
                !kept.is_empty() && kept.iter().all(|transfer| transfer.link == Link::Missing),
            ),
            (A_LINKED_TRANSFER, any(Link::Other)),
        ])
    }
}

fn listed(base: &Option<Vec<Transfer>>) -> &[Transfer] {
    base.as_deref().unwrap_or_default()
}

/// The base with no ethscription hash on any transfer, and one more such
/// transfer, so that the list is never empty.
fn unlinked(base: &[Transfer]) -> Vec<Transfer> {
    let stripped: Vec<Transfer> = base
        .iter()
        .map(|transfer| Transfer {
            link: Link::Missing,
            ..transfer.clone()
        })
        .collect();

    with_added(&stripped, vec![transfer("0xa0", 6, 0, None, Link::Missing)])
}

fn unlinked_after_creation(base: &[Transfer]) -> Vec<Transfer> {
    with_added(
        &creation_only(base),
        vec![transfer("0xa1", 6, 0, None, Link::Missing)],
    )
}

oracle_property!(
    has_transfers,
    Property {
        id: "has-transfers",
        law: Law {
            statement: "For every upstream record, has_transfers in the default output is true exactly when Record::transfers() is not empty, which is when the record has a transfer other than its creation event, the transfer whose ethscription hash is its own transaction hash",
            authority: "Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: has_transfers is true exactly when the record has a transfer other than its creation event, as normalize_transfers defines it",
            limits: "every transfer has a transaction hash, and its ethscription hash is that hash, another hash, or absent, never empty text or null; at most 15 transfers; it says nothing about the other fields of the default output or of a transfer",
        },
        owns: &[
            "src/normalize.rs#has_transfers",
            "src/normalize.rs#Record::transfers",
        ],
        oracle: Flag,
        histories: Histories::generated(option::of(transfer_lists()))
            .fixed_seeds(&[1, 2])
            .state(A_CREATION_EVENT)
            .state(NO_TRANSFERS)
            .state(NO_LIST)
            .state(UNLINKED_ONLY)
            .state(A_LINKED_TRANSFER)
            .constructed(
                "a transfer without a hash after the creation",
                &[A_CREATION_EVENT, UNLINKED_ONLY],
                |base| Some(unlinked_after_creation(listed(base))),
            )
            .constructed("every transfer without a hash", &[UNLINKED_ONLY], |base| {
                Some(unlinked(listed(base)))
            })
            .constructed("blocks 9, 100, and 10 with a hash", &[A_LINKED_TRANSFER], |base| {
                Some(three_blocks(listed(base)))
            })
            .constructed(
                "creation events only",
                &[A_CREATION_EVENT, NO_TRANSFERS],
                |base| Some(creation_only(listed(base))),
            )
            .constructed("an empty list", &[NO_TRANSFERS], |_| Some(Vec::new()))
            .constructed("no list", &[NO_LIST], |_| None),
        work: None,
    }
    .calibrate_trace(
        "a transfer without a hash not counted",
        HAS_TRANSFERS,
        HistoryRef::Constructed("a transfer without a hash after the creation"),
        |trace, _| trace.replace("has_transfers", false),
    )
    .calibrate_trace(
        "the creation event counted",
        HAS_TRANSFERS,
        HistoryRef::Constructed("creation events only"),
        |trace, _| trace.replace("has_transfers", true),
    )
    .calibrate_trace(
        "the transfers of a record dropped",
        HAS_TRANSFERS,
        HistoryRef::Constructed("blocks 9, 100, and 10 with a hash"),
        |trace, _| trace.replace("any transfer", false),
    )
);

/// One upstream record and one selection. `fields` are the upstream fields
/// other than the transfers, and the two lists are as a caller writes them.
#[derive(Clone, Debug)]
struct Selected {
    fields: Map<String, Value>,
    transfers: Option<Vec<Transfer>>,
    with: Option<String>,
    only: Option<String>,
    latest_transfer: bool,
}

struct Names {
    with: Vec<String>,
    only: Vec<String>,
}

/// `FieldSelection::new`: a list is names between commas, each one trimmed,
/// and no list and an empty list name nothing.
fn names(list: &Option<String>) -> Vec<String> {
    match list.as_deref() {
        None | Some("") => Vec::new(),
        Some(list) => list
            .split(',')
            .map(|name| name.trim().to_string())
            .collect(),
    }
}

fn upstream_record(selected: &Selected) -> Map<String, Value> {
    let mut upstream = selected.fields.clone();
    if let Some(transfers) = &selected.transfers {
        let list: Vec<Value> = transfers.iter().map(upstream_transfer).collect();
        upstream.insert("ethscription_transfers".to_string(), Value::Array(list));
    }

    upstream
}

/// What upstream gives for a field, when it gives a value that is not `null`.
fn given<'a>(selected: &'a Selected, field: &str) -> Option<&'a Value> {
    selected.fields.get(field).filter(|value| !value.is_null())
}

/// The fields that the two laws owe, each with the law of its value.
type Owed = BTreeMap<String, (&'static str, Value)>;

/// Which fields, and one value per field. `normalized` is every field of the
/// default output with `event_log_index`, and `transfers` are the transfers
/// of the record, newest first.
fn owed_fields(
    selected: &Selected,
    names: &Names,
    normalized: &Map<String, Value>,
    transfers: &[Value],
) -> Owed {
    let mut owed = BTreeMap::new();
    let wants = |field: &str| names.with.iter().any(|name| name == field);
    let listed = |field: &String| names.only.is_empty() || names.only.contains(field);

    for (field, value) in normalized {
        let shown = field != "event_log_index" && listed(field);
        if shown || wants(field) {
            owed.insert(field.clone(), (ONE_VALUE, value.clone()));
        }
    }

    if selected.latest_transfer
        && let Some(latest) = transfers.first()
    {
        owed.insert(
            "latest_transfer_hash".to_string(),
            (WHICH_FIELDS, latest["transaction_hash"].clone()),
        );
        owed.insert(
            "latest_transfer_block".to_string(),
            (WHICH_FIELDS, latest["block_number"].clone()),
        );
    }

    for name in &names.with {
        if owed.contains_key(name) {
            continue;
        }
        if TRANSFER_NAMES.contains(&name.as_str()) {
            if selected.transfers.is_some() {
                owed.insert(
                    name.clone(),
                    (WHICH_FIELDS, Value::Array(transfers.to_vec())),
                );
            }
            continue;
        }
        if !UPSTREAM_FIELDS.contains(&name.as_str()) {
            continue;
        }

        if let Some(value) = given(selected, name) {
            owed.insert(name.clone(), (WHICH_FIELDS, value.clone()));
        }
    }

    owed
}

struct Selection;

impl Oracle for Selection {
    type History = Selected;
    type Expected = Names;

    fn model(&self, selected: &Selected, _trace: &Trace) -> Names {
        Names {
            with: names(&selected.with),
            only: names(&selected.only),
        }
    }

    /// The record goes in as upstream JSON, as the client reads it. The
    /// default output is recorded with `event_log_index`, which is the one
    /// normalized field that it hides.
    fn driver(&self, selected: &Selected, observe: &mut Observer) {
        let upstream = Value::Object(upstream_record(selected));
        let raw: RawEthscription = from_value(upstream).expect("an upstream record");
        let record = Record::from(raw);

        let every_field = FieldSelection::new(Some("event_log_index"), None, false);
        observe.observe("normalized", record.select(&every_field));
        observe.observe(
            "transfers",
            to_value(record.transfers()).expect("transfers as JSON"),
        );

        let selection = FieldSelection::new(
            selected.with.as_deref(),
            selected.only.as_deref(),
            selected.latest_transfer,
        );
        observe.observe("selected", record.select(&selection));
    }

    fn check(&self, selected: &Selected, trace: &Trace, names: &Names) -> Verdict {
        let normalized = trace.first("normalized").and_then(Value::as_object);
        let transfers = trace.first("transfers").and_then(Value::as_array);
        let result = trace.first("selected").and_then(Value::as_object);
        let (Some(normalized), Some(transfers), Some(result)) = (normalized, transfers, result)
        else {
            return violation("selected", WHICH_FIELDS, "the result is not a JSON object");
        };
        let owed = owed_fields(selected, names, normalized, transfers);

        let extra = result.keys().find(|field| !owed.contains_key(*field));
        if let Some(field) = extra {
            let difference =
                format!("the result holds `{field}`, which the selection does not give");
            return violation("selected", WHICH_FIELDS, &difference);
        }

        for (field, (law, value)) in &owed {
            let Some(found) = result.get(field) else {
                let difference = format!("the result lacks `{field}`");
                return violation("selected", WHICH_FIELDS, &difference);
            };
            if found != value {
                let difference = format!("`{field}` is {found}, and its owed value is {value}");
                return violation("selected", law, &difference);
            }
        }

        Verdict::Pass
    }

    fn reached(&self, selected: &Selected, _trace: &Trace, names: &Names) -> Vec<String> {
        let wants = |field: &str| names.with.iter().any(|name| name == field);
        let dropped = |field: &&str| {
            !names.only.is_empty()
                && names.only.iter().all(|name| name != field)
                && wants(field)
                && given(selected, field).is_some_and(Value::is_number)
        };
        let log_index = given(selected, "event_log_index").is_some();
        let upstream_only = |field: &&str| {
            wants(field) && !["event_log_index", "ethscription_transfers"].contains(field)
        };
        let transfers_asked = TRANSFER_NAMES.iter().any(|name| wants(name));
        let kept = selected
            .transfers
            .as_ref()
            .map_or(0, |transfers| newest_first(transfers).len());
        let known = |name: &String| {
            UPSTREAM_FIELDS.contains(&name.as_str())
                || NORMALIZED_ONLY.contains(&name.as_str())
                || name == "transfers"
        };
        let lists = [selected.with.as_deref(), selected.only.as_deref()];

        entered(&[
            (
                NO_SELECTION,
                names.with.is_empty() && names.only.is_empty() && !selected.latest_transfer,
            ),
            (ONLY_SOME, !names.only.is_empty()),
            (A_DROPPED_NUMBER, NUMBER_FIELDS.iter().any(dropped)),
            (THE_LOG_INDEX_ASKED, log_index && wants("event_log_index")),
            (THE_LOG_INDEX_HIDDEN, log_index && !wants("event_log_index")),
            (
                AN_UPSTREAM_FIELD,
                [
                    "current_owner",
                    "previous_owner",
                    "content_uri",
                    "ethscription_number",
                ]
                .iter()
                .any(|field| wants(field) && given(selected, field).is_some()),
            ),
            (
                A_FIELD_UPSTREAM_LACKS,
                UPSTREAM_FIELDS
                    .iter()
                    .filter(|field| upstream_only(field))
                    .any(|field| given(selected, field).is_none()),
            ),
            (
                TRANSFERS_ASKED,
                transfers_asked && selected.transfers.is_some(),
            ),
            (
                TRANSFERS_ABSENT,
                transfers_asked && selected.transfers.is_none(),
            ),
            (LATEST_OF_SOME, selected.latest_transfer && kept > 0),
            (LATEST_OF_NONE, selected.latest_transfer && kept == 0),
            (
                AN_UNKNOWN_NAME,
                names
                    .with
                    .iter()
                    .chain(&names.only)
                    .any(|name| !known(name)),
            ),
            (
                SPACES,
                lists.iter().flatten().any(|list| list.contains(' ')),
            ),
        ])
    }
}

/// Fields of the default output that the upstream record does not have under
/// the same name. The oracle uses them only to write lists and to count the
/// unknown names of a history.
const NORMALIZED_ONLY: [&str; 16] = [
    "attachment_media_type",
    "attachment_path",
    "block_datetime",
    "block_hash",
    "content_path",
    "content_type",
    "ethscription_id",
    "has_transfers",
    "is_esip3",
    "is_esip4",
    "is_esip6",
    "is_esip8",
    "media_subtype",
    "receiver",
    "transaction_value",
    "latest_transfer_hash",
];

/// A whole number as upstream sends it: a JSON number, text, text with `.0`,
/// or `null`.
fn upstream_numbers() -> impl Strategy<Value = Value> {
    let whole = prop_oneof![0_u64..=12, 18_999_995_u64..=19_000_005];

    prop_oneof![
        3 => whole.clone().prop_map(|value| json!(value)),
        2 => whole.clone().prop_map(|value| json!(value.to_string())),
        1 => whole.prop_map(|value| json!(format!("{value}.0"))),
        1 => Just(Value::Null),
    ]
}

/// An upstream record: the transaction hash, and each other field present or
/// absent.
fn upstream_fields() -> impl Strategy<Value = Map<String, Value>> {
    let numbers = vec(option::of(upstream_numbers()), NUMBER_FIELDS.len());
    let texts = vec(
        option::of("(0x[0-9a-f]{1,6}|[a-z]{1,6}/[a-z]{1,6})?"),
        TEXT_FIELDS.len(),
    );

    (numbers, texts, option::of(any::<bool>()), "0x[0-9a-f]{6}").prop_map(
        |(numbers, texts, esip6, hash)| {
            let numbers = NUMBER_FIELDS.iter().zip(numbers);
            let texts = TEXT_FIELDS
                .iter()
                .zip(texts)
                .map(|(field, text)| (field, text.map(Value::String)));
            let esip6 = [(&"esip6", esip6.map(Value::Bool))];
            let hash = [(&"transaction_hash", Some(Value::String(hash)))];

            numbers
                .chain(texts)
                .chain(esip6)
                .chain(hash)
                .filter_map(|(field, value)| Some((field.to_string(), value?)))
                .collect()
        },
    )
}

/// A list of up to four names of either record, of the transfers, or of
/// nothing, with or without spaces around a name, or no list.
fn name_lists() -> impl Strategy<Value = Option<String>> {
    let pool: Vec<&str> = UPSTREAM_FIELDS
        .iter()
        .chain(&NORMALIZED_ONLY)
        .copied()
        .chain(["transfers", "nope", ""])
        .collect();
    let name = (select(vec!["", " "]), select(pool), select(vec!["", " "]))
        .prop_map(|(before, name, after)| format!("{before}{name}{after}"));

    option::of(vec(name, 0..=4).prop_map(|names| names.join(",")))
}

fn selections() -> impl Strategy<Value = Selected> {
    (
        upstream_fields(),
        option::of(transfer_lists()),
        name_lists(),
        name_lists(),
        any::<bool>(),
    )
        .prop_map(
            |(fields, transfers, with, only, latest_transfer)| Selected {
                fields,
                transfers,
                with,
                only,
                latest_transfer,
            },
        )
}

fn selecting(base: &Selected, with: Option<&str>, only: Option<&str>, latest: bool) -> Selected {
    Selected {
        with: with.map(str::to_string),
        only: only.map(str::to_string),
        latest_transfer: latest,
        ..base.clone()
    }
}

fn having(mut selected: Selected, field: &str, value: Value) -> Selected {
    selected.fields.insert(field.to_string(), value);
    selected
}

fn lacking(mut selected: Selected, field: &str) -> Selected {
    selected.fields.remove(field);
    selected
}

fn with_transfers(base: &Selected, transfers: Option<Vec<Transfer>>) -> Selected {
    Selected {
        transfers,
        ..base.clone()
    }
}

fn base_transfers(base: &Selected) -> Vec<Transfer> {
    base.transfers.clone().unwrap_or_default()
}

fn dropped_numbers(base: &Selected) -> Selected {
    let asked = selecting(
        base,
        Some("block_number,gas_price,transaction_index"),
        Some("creator"),
        false,
    );
    let asked = having(asked, "block_number", json!(19_000_000));
    let asked = having(asked, "gas_price", json!("10.0"));

    having(asked, "transaction_index", json!(7))
}

/// The clean result with one change by `edit`.
fn change(trace: &Trace, edit: impl FnOnce(&mut Map<String, Value>)) -> Option<Trace> {
    let mut result = trace.first("selected")?.as_object()?.clone();
    edit(&mut result);
    trace.replace("selected", result)
}

oracle_property!(
    record_select,
    Property {
        id: "record-select",
        law: Law {
            statement: "For every record and every selection, a field of the default output has the same value in the result as in the default output, and event_log_index has its normalized value. The result holds these fields and no others: each field of the default output that `only` lists, or all of them when `only` is empty; event_log_index only when `with` names it and the record has one; each field of the default output that `with` names, and each field of the upstream record that `with` names and upstream gives a value that is not null, with that value; the transfers, newest first, under `transfers` and `ethscription_transfers` when `with` names them and upstream gives a list; latest_transfer_hash and latest_transfer_block of the newest transfer when latest_transfer is set and a transfer exists. FieldSelection::new reads a list as names between commas and trims each name",
            authority: "src/normalize.rs, the doc comments of Record::select and FieldSelection::new and the tests test_select_no_filters to test_select_latest_transfer_no_transfers; Decision by Charlike Mike Reagent (GitHub tunnckoCore), 2026-12-09: an upstream value for a field of the default output is a bug",
            limits: "it says nothing about the values of the default output, which normalize_ethscription computes; lists of at most four names; whole numbers below 20 million",
        },
        owns: &[
            "src/normalize.rs#Record::select",
            "src/normalize.rs#FieldSelection::new",
        ],
        oracle: Selection,
        histories: Histories::generated(selections())
            .fixed_seeds(&[1, 2])
            .state(NO_SELECTION)
            .state(ONLY_SOME)
            .state(A_DROPPED_NUMBER)
            .state(THE_LOG_INDEX_ASKED)
            .state(THE_LOG_INDEX_HIDDEN)
            .state(AN_UPSTREAM_FIELD)
            .state(A_FIELD_UPSTREAM_LACKS)
            .state(TRANSFERS_ASKED)
            .state(TRANSFERS_ABSENT)
            .state(LATEST_OF_SOME)
            .state(LATEST_OF_NONE)
            .state(AN_UNKNOWN_NAME)
            .state(SPACES)
            .constructed("no lists", &[NO_SELECTION], |base| {
                selecting(base, None, None, false)
            })
            .constructed("two empty lists", &[NO_SELECTION], |base| {
                selecting(base, Some(""), Some(""), false)
            })
            .constructed("only two fields", &[ONLY_SOME], |base| {
                selecting(base, None, Some("creator,block_number"), false)
            })
            .constructed(
                "three numbers that only dropped",
                &[A_DROPPED_NUMBER, ONLY_SOME],
                dropped_numbers,
            )
            .constructed("the log index with every field", &[THE_LOG_INDEX_ASKED], |base| {
                let asked = selecting(base, Some("event_log_index"), None, false);
                having(asked, "event_log_index", json!(3))
            })
            .constructed(
                "the log index after only dropped it",
                &[THE_LOG_INDEX_ASKED, A_DROPPED_NUMBER, ONLY_SOME],
                |base| {
                    let asked = selecting(base, Some("event_log_index"), Some("creator"), false);
                    having(asked, "event_log_index", json!(3))
                },
            )
            .constructed(
                "the log index in only and not in with",
                &[THE_LOG_INDEX_HIDDEN, ONLY_SOME],
                |base| {
                    let hidden = selecting(base, None, Some("event_log_index,creator"), false);
                    having(hidden, "event_log_index", json!("4"))
                },
            )
            .constructed("two upstream fields", &[AN_UPSTREAM_FIELD], |base| {
                let asked = selecting(base, Some("current_owner,content_uri"), None, false);
                let asked = having(asked, "current_owner", json!("0xowner"));
                having(asked, "content_uri", json!("data:,hello"))
            })
            .constructed(
                "an owner and a log index that upstream does not give",
                &[A_FIELD_UPSTREAM_LACKS],
                |base| {
                    let asked = selecting(base, Some("previous_owner,event_log_index"), None, false);
                    lacking(lacking(asked, "previous_owner"), "event_log_index")
                },
            )
            .constructed("both names of the transfers", &[TRANSFERS_ASKED], |base| {
                let asked = selecting(base, Some("transfers,ethscription_transfers"), None, false);
                with_transfers(&asked, Some(three_blocks(&base_transfers(base))))
            })
            .constructed(
                "the transfers after only dropped every field",
                &[TRANSFERS_ASKED, ONLY_SOME, AN_UNKNOWN_NAME],
                |base| {
                    let asked = selecting(base, Some("transfers"), Some("nope"), false);
                    with_transfers(&asked, Some(base_transfers(base)))
                },
            )
            .constructed("the transfers of a record without a list", &[TRANSFERS_ABSENT], |base| {
                let asked = selecting(base, Some("transfers,ethscription_transfers"), None, false);
                with_transfers(&asked, None)
            })
            .constructed("the latest of three blocks", &[LATEST_OF_SOME], |base| {
                let asked = selecting(base, None, Some("creator"), true);
                with_transfers(&asked, Some(three_blocks(&base_transfers(base))))
            })
            .constructed("the latest of creation events", &[LATEST_OF_NONE], |base| {
                let asked = selecting(base, None, None, true);
                with_transfers(&asked, Some(creation_only(&base_transfers(base))))
            })
            .constructed("the latest of a record without a list", &[LATEST_OF_NONE], |base| {
                let asked = selecting(base, Some("transfers"), None, true);
                with_transfers(&asked, None)
            })
            .constructed("names that no record has", &[AN_UNKNOWN_NAME, ONLY_SOME], |base| {
                selecting(base, Some("nope,latest_transfer_block"), Some("creator,nope"), false)
            })
            .constructed("spaces around each name", &[SPACES, ONLY_SOME, AN_UPSTREAM_FIELD], |base| {
                let asked = selecting(
                    base,
                    Some(" current_owner , block_hash"),
                    Some(" creator ,block_number "),
                    false,
                );
                having(asked, "current_owner", json!("0xowner"))
            }),
        work: None,
    }
    .calibrate_trace(
        "the upstream number for a field of the default output",
        ONE_VALUE,
        HistoryRef::Constructed("three numbers that only dropped"),
        |trace, _| change(trace, |result| {
            result.insert("block_number".to_string(), json!(19_000_000));
        }),
    )
    .with_difference("`block_number` is 19000000")
    .calibrate_trace(
        "the upstream text of a price",
        ONE_VALUE,
        HistoryRef::Constructed("three numbers that only dropped"),
        |trace, _| change(trace, |result| {
            result.insert("gas_price".to_string(), json!("10.0"));
        }),
    )
    .with_difference("`gas_price` is \"10.0\"")
    .calibrate_trace(
        "the upstream number for the log index",
        ONE_VALUE,
        HistoryRef::Constructed("the log index after only dropped it"),
        |trace, _| change(trace, |result| {
            result.insert("event_log_index".to_string(), json!(3));
        }),
    )
    .calibrate_trace(
        "a field that only does not list",
        WHICH_FIELDS,
        HistoryRef::Constructed("only two fields"),
        |trace, _| {
            let hash = trace.first("normalized")?.get("transaction_hash")?.clone();
            change(trace, |result| {
                result.insert("transaction_hash".to_string(), hash);
            })
        },
    )
    .with_difference("the result holds `transaction_hash`")
    .calibrate_trace(
        "the log index without with",
        WHICH_FIELDS,
        HistoryRef::Constructed("the log index in only and not in with"),
        |trace, _| change(trace, |result| {
            result.insert("event_log_index".to_string(), json!("4"));
        }),
    )
    .with_difference("the result holds `event_log_index`")
    .calibrate_trace(
        "a field that with names left out",
        WHICH_FIELDS,
        HistoryRef::Constructed("three numbers that only dropped"),
        |trace, _| change(trace, |result| {
            result.remove("transaction_index");
        }),
    )
    .with_difference("the result lacks `transaction_index`")
    .calibrate_trace(
        "one name of the transfers left out",
        WHICH_FIELDS,
        HistoryRef::Constructed("both names of the transfers"),
        |trace, _| change(trace, |result| {
            result.remove("transfers");
        }),
    )
    .with_difference("the result lacks `transfers`")
    .calibrate_trace(
        "the oldest transfer as the latest",
        WHICH_FIELDS,
        HistoryRef::Constructed("the latest of three blocks"),
        |trace, _| {
            let oldest = trace.first("transfers")?.as_array()?.last()?.clone();
            change(trace, |result| {
                result.insert("latest_transfer_hash".to_string(), oldest["transaction_hash"].clone());
                result.insert("latest_transfer_block".to_string(), oldest["block_number"].clone());
            })
        },
    )
    .calibrate_trace(
        "the latest fields of a record with no transfer",
        WHICH_FIELDS,
        HistoryRef::Constructed("the latest of creation events"),
        |trace, _| change(trace, |result| {
            result.insert("latest_transfer_hash".to_string(), json!(""));
        }),
    )
    .calibrate_trace(
        "an upstream field with another value",
        WHICH_FIELDS,
        HistoryRef::Constructed("two upstream fields"),
        |trace, _| change(trace, |result| {
            result.insert("current_owner".to_string(), json!(""));
        }),
    )
    .calibrate_trace(
        "a null for an owner that upstream does not give",
        WHICH_FIELDS,
        HistoryRef::Constructed("an owner and a log index that upstream does not give"),
        |trace, _| {
            change(trace, |result| {
                result.insert("previous_owner".to_string(), Value::Null);
            })
        },
    )
    .with_difference("the result holds `previous_owner`")
    .calibrate_trace(
        "names that keep their spaces",
        WHICH_FIELDS,
        HistoryRef::Constructed("spaces around each name"),
        |trace, _| change(trace, |result| result.clear()),
    )
);
