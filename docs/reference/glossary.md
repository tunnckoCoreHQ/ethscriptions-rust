---
title: Glossary
description: The terms of ethscriptions-rust, one meaning each
---

# Glossary

This glossary owns the terms of ethscriptions-rust. Use one term for one concept, and repeat it. The file `GLOSSARY.md` in the root is a link to this page.

## Language

**Ethscription**:
Content that somebody wrote into an Ethereum transaction as a data URI. Its ID is the hash of that transaction, and it also has a number.
_Avoid_: NFT, token, inscription (that is the act)

**Inscribe**:
Send the transaction that creates an ethscription.
_Avoid_: Mint

**Calldata**:
The input field of the transaction, which holds the data URI of an ethscription.

**Attachment**:
A second content of an ethscription, which the transaction carries in blobs (ESIP-8).
_Avoid_: Blobscription

**Ethscription name**:
A short text such as `wgw`, inscribed as `data:,wgw`. `eths resolve` gives the address of its owner.

**Dry run**:
An inscription that checks the content, the signer, and the cost, and sends no transaction.

**Stable release**:
A version that a merged release pull request made, with the tag `v<version>`.
_Avoid_: Production release, latest

**Nightly**:
The build of the last change on `master` that a user gets before the next stable release.
_Avoid_: Canary, snapshot
