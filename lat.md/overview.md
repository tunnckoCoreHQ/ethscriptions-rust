# Overview

The repo holds a CLI and a Rust library that inscribe, read, and validate Ethscriptions. The data comes from the public Ethscriptions API, and a transaction goes to an Ethereum RPC.

## The parts

The folder `site` builds the landing page and the docs from `docs`. The other parts are what the repo ships.

| Part | What it is |
| --- | --- |
| `crates/ethscriptions-sdk` | The library. It holds the behavior, and it knows nothing of the command line. |
| `crates/ethscriptions` | The binary `eths`. It reads arguments, calls the library, and prints. |
| `crates/ethscriptions-api` | An HTTP API that has no routes yet. It has `publish = false`, and no job builds a release of it or deploys it. |
| `docs` | The documents for users and their agents. |
| `site` | The site, which publishes `docs` under `/docs`. |

The domain `ethscriptions.wgw.lol` belongs to another app, the Calldata Ethscriptions API. This repo deploys nothing there.

## Upstreams

The type [[crates/ethscriptions-sdk/src/client.rs#Client]] holds every outside address, so a test points it at a stub and needs no network.

| Upstream | What it gives |
| --- | --- |
| `api.ethscriptions.com/v2` | The ethscriptions. `--base-url` or `ETHS_BASE_URL` sets another one. |
| `api.ensdata.net` | The address of an ENS name |
| `ethgastracker.com` | The gas prices |

## TLS

The workspace uses `reqwest` with rustls. The default of `reqwest` links the OpenSSL of the system.

With that default, `cargo install` fails on a machine without the OpenSSL headers, and a released binary runs only where the same OpenSSL version is installed.

## Oracle tests

The files `crates/ethscriptions-sdk/tests/*_oracle.rs` hold the laws of the library, and `cargo test` runs them. The root `AGENTS.md` says how to work with them.
