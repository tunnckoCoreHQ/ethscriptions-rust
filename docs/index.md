---
title: Ethscriptions in Rust
description: The CLI eths and the library ethscriptions-sdk, to inscribe, read, and validate Ethscriptions
sidebar:
  label: Introduction
---

# Ethscriptions in Rust

An ethscription is content that somebody wrote into an Ethereum transaction. The CLI `eths` inscribes, reads, and validates ethscriptions from the terminal. The library `ethscriptions-sdk` does the same from Rust.

- [Install](guide/install.md): the CLI, the library, and the nightly
- [Commands](guide/commands.md): every command, with examples
- [Glossary](reference/glossary.md): the terms, one meaning each

The API of the library is on [docs.rs](https://docs.rs/ethscriptions-sdk).

## A first look

These commands need no key and send nothing:

```sh
eths get 123 --only transaction_hash,creator,content_type
eths estimate "hello"
eths sha "hello" | eths validate sha256
```
