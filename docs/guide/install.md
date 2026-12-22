---
title: Install
description: How to install the CLI, the library, and the nightly
---

# Install

The crate is `ethscriptions`, and the binary is `eths`. The build needs a stable Rust toolchain and a C compiler:

```sh
cargo install --locked ethscriptions
eths --version
```

A program that links the library uses `ethscriptions-sdk`:

```sh
cargo add ethscriptions-sdk
```

## Without Rust

Each [release](https://github.com/tunnckoCoreHQ/ethscriptions-rust/releases) has the binary for Linux on `x86_64` and `aarch64`:

```sh
curl -fsSL "https://github.com/tunnckoCoreHQ/ethscriptions-rust/releases/latest/download/eths-$(uname -m)-unknown-linux-gnu.tar.gz" \
  | tar -xz -C ~/.local/bin eths
```

## Nightly

The [nightly](https://github.com/tunnckoCoreHQ/ethscriptions-rust/releases/tag/nightly) is the build of the last change on `master`. Cargo takes a nightly only by its exact version, and the notes of the release give the command.
