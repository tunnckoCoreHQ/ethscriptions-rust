---
title: Commands
description: Every command of eths, with examples and the settings from the environment
---

# Commands

Run `eths help` for the list, and `eths help <command>` for every option of one command.

| Command | What it does |
| --- | --- |
| `eths get` | Fetches one ethscription by transaction hash or number |
| `eths list` | Lists ethscriptions, with filters such as `--creator` and `--content-type` |
| `eths recent` | Lists the latest creations and transfers |
| `eths transfers` | Lists the transfers of one ethscription |
| `eths content` | Downloads the content of an ethscription |
| `eths attachment` | Downloads the attachment of an ethscription |
| `eths exists` | Checks if content is already inscribed |
| `eths resolve` | Resolves an ENS name or an ethscription name to an address |
| `eths profile` | Fetches the profile of a user, or what the user created or owns |
| `eths gas` | Prints the current gas prices |
| `eths estimate` | Estimates what an inscription costs |
| `eths inscribe` | Inscribes content, as calldata or as blobs |
| `eths encode` | Encodes input as a hash, hex, base64, or a data URI |
| `eths sha` | Prints the SHA-256 of data |
| `eths validate` | Validates an address, a hash, hex, a SHA-256, a data URI, or an ID |

Two options work with every command. `--pretty` indents the JSON, and `--base-url` sets another Ethscriptions API.

## Read an ethscription

```sh
eths get 123 --only transaction_hash,creator,content_type
# {"content_type":"image/png","creator":"0xad96…","transaction_hash":"0x3cdf…"}

eths content 123 --output 123.png
```

An ID is a transaction hash or a number. Without `--output`, `eths content` writes the bytes to stdout.

## Pipe commands together

Most commands read their input from stdin:

```sh
eths sha --name wgw | eths exists
cat package.json | eths sha | eths exists
echo 123 | eths get
```

`eths sha --name wgw` prints the SHA-256 of `data:,wgw`, which is the content of the ethscription name `wgw`.

## Encode and validate

```sh
eths sha "hello"
# 2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824

eths encode --data-uri --raw "hello"
# data:text/plain,hello

eths validate address 0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045
# true
```

## Inscribe

A real inscription costs ETH, and nobody can undo it. Start with `--dry-run`, which checks the content, the signer, and the cost, and sends nothing:

```sh
eths inscribe --dry-run --file ./image.png
```

Without `--dry-run`, the same command sends the transaction and prints its hash. The new ethscription belongs to the address of the signer, or to the address in `--to`.

- `--blobs` sends the content as an EIP-4844 blob transaction.
- `--gzip` compresses the calldata of a file or stdin.
- `--optimize` makes a PNG or JPEG smaller first.
- `--esip6` allows content that is already inscribed. Without it, the command refuses a duplicate.

Keep the key out of the command line, because the shell saves it in its history. Use the environment, or a file with `--env-file`.

## Settings from the environment

| Variable | What it sets |
| --- | --- |
| `ETHS_PRIVATE_KEY` | The private key that signs an inscription |
| `ETHS_MNEMONIC` | The mnemonic that signs, when there is no private key |
| `ETHS_RPC_URL` | The Ethereum RPC that gets the transaction |
| `ETHS_BASE_URL` | The Ethscriptions API |
| `ETHS_CACHE_DIR` | The folder of the cache, else `eths` in `$XDG_CACHE_HOME` or in `~/.cache` |

An option on the command line wins over the environment, and the environment wins over the file of `--env-file`.
