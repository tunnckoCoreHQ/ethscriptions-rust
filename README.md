# ethscriptions-rust [![license](https://badgen.net/github/license/tunnckoCoreHQ/ethscriptions-rust)](LICENSE) [![docs.rs](https://badgen.net/badge/docs.rs/ethscriptions-sdk/blue?icon=rust)](https://docs.rs/ethscriptions-sdk)

[![depot ci](https://badgen.net/github/checks/tunnckoCoreHQ/ethscriptions-rust/master?label=depot%20ci&icon=https://depot.dev/favicon-dark/favicon.svg)](https://github.com/tunnckoCoreHQ/ethscriptions-rust/commits/master)
[![stable](https://badgen.net/https/github.com/tunnckoCoreHQ/ethscriptions-rust/releases/latest/download/badge.json)](https://crates.io/crates/ethscriptions)
[![nightly](https://badgen.net/https/github.com/tunnckoCoreHQ/ethscriptions-rust/releases/download/nightly/badge.json)](https://github.com/tunnckoCoreHQ/ethscriptions-rust/releases/tag/nightly)

Ethscriptions in Rust: the CLI `eths` and the library `ethscriptions-sdk`. They inscribe, read, and validate Ethscriptions.

**Thank you, [Depot CI](https://depot.dev/products/ci), for powering our builds, deployments, and publishing.**

[Site](https://ethscriptions-rust.wgw.lol) - [Docs](https://ethscriptions-rust.wgw.lol/docs) - [Glossary](https://github.com/tunnckoCoreHQ/ethscriptions-rust/blob/master/docs/reference/glossary.md) - [Knowledge base](https://github.com/tunnckoCoreHQ/ethscriptions-rust/blob/master/lat.md/lat.md)

## Install

The crate is `ethscriptions`, and the binary is `eths`:

```sh
cargo install --locked ethscriptions
```

A program that links the library uses `ethscriptions-sdk`:

```sh
cargo add ethscriptions-sdk
```

The page [Install](https://ethscriptions-rust.wgw.lol/docs/guide/install) has the binaries for Linux and the nightly.

## Use

```sh
eths get 123 --only transaction_hash,creator    # read one ethscription
eths content 123 --output 123.png               # download its content
eths sha --name wgw | eths exists               # is this name taken?
eths estimate "hello"                           # what would it cost?
eths inscribe --dry-run "hello"                 # check everything, send nothing
```

The output is JSON, or plain text for a single value. Most commands also read their input from stdin, and `--pretty` indents the JSON. The page [Commands](https://ethscriptions-rust.wgw.lol/docs/guide/commands) has every command.

`eths inscribe` signs with the key in `ETHS_PRIVATE_KEY` or `ETHS_MNEMONIC`. Without `--dry-run`, it sends a transaction that costs ETH and that nobody can undo.

## License

MPL-2.0. See [LICENSE](LICENSE).
