# stellar-tripwire

[![CI](https://github.com/Protocol-Nok/stellar-tripwire/actions/workflows/ci.yml/badge.svg)](https://github.com/Protocol-Nok/stellar-tripwire/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

**Replays rare-but-valid Stellar ledger shapes through SDKs and indexers, and reports where they disagree with the network and with each other.**

[Corpus](https://github.com/Protocol-Nok/stellar-tripwire-corpus) | [GitHub Action](https://github.com/Protocol-Nok/stellar-tripwire-action) | [Adapter protocol](docs/adapter-protocol.md) | [Check kinds](docs/checks.md) | [Replay protocol](docs/replay-protocol.md) | [Per-CAP coverage](docs/cap-coverage.md)

Every application that reads the ledger decodes XDR, and rare shapes keep breaking those readers because nobody tested them. A fix lands in one SDK and never reaches the others. Tripwire turns each of those bugs into a regression test that every implementation can run.

> Status: early. Four adapters (JavaScript, Go, Java, Python), fourteen corpus entries (one captured from a real ledger, thirteen synthetic), six check kinds, an indexer replay harness with six entries (two built around real transactions) and two reference indexers, and all three planned linter rules. See [Roadmap](ROADMAP.md).

## What it already catches

Four synthetic entries, each tied to a public sighting. Run against `@stellar/stellar-sdk` releases from before the fixes:

| Entry | Sighting | 17.2.0 (pre-fix) | 17.4.0 |
|---|---|---|---|
| `scval-map-key-collision` | [js-stellar-sdk#1789](https://github.com/stellar/js-stellar-sdk/issues/1789) | **FAIL**: 2 entries in the XDR, 1 after `scValToNative`, no error | pass |
| `muxed-ids-boundary` | [js-stellar-sdk#1785](https://github.com/stellar/js-stellar-sdk/issues/1785) | **FAIL**: accepts `"0x10"`, `" 16 "`, `""` as muxed IDs | pass |
| `lp-asset-issuer-order` | [js-stellar-sdk#1766](https://github.com/stellar/js-stellar-sdk/issues/1766) | **FAIL**: rejects a pool asset pair the network accepts | pass |
| `set-options-signed-payload-signer` | [wallet-backend#729](https://github.com/stellar/wallet-backend/issues/729) | pass | pass |

`scripts/prove-detection.sh` re-runs this in CI, so a check that stops detecting its bug fails the build.

A fifth entry, `captured-testnet-signed-payload-signer`, is not constructed — it's a
real transaction from Stellar testnet (ledger 4437357, the exact ledger
[wallet-backend#716](https://github.com/stellar/wallet-backend/issues/716) names as
already containing this shape), checked in verbatim. It currently passes against
both SDK releases above; see [ADR 0003](docs/adr/0003-captured-entry-provenance.md)
for how captured entries are sourced and verified.

A sixth entry, `soroban-auth-nested-address-credentials`, has no sighting. It's there
because the [per-CAP audit](docs/cap-coverage.md) found that no entry had ever
populated a `SorobanAuthorizationEntry` (CAP-0046-11). It has address credentials with
a nonce of `i64::MIN` and a three-level invocation tree. All four adapters decode and
re-encode it byte for byte on their current SDKs, and so does JS 17.2.0.

The [Go adapter](adapters/go) independently confirms a different real bug of the
same class: [`github.com/stellar/go-stellar-sdk`](https://github.com/stellar/go-stellar-sdk)`@v0.7.1`'s
`xdr.NewPoolId` ordered assets by strkey text instead of raw bytes, wrongly
rejecting the same pool-asset-order shape JS got wrong. Fixed in `v0.7.2`
([PR #5974](https://github.com/stellar/go-stellar-sdk/pull/5974));
`scripts/prove-detection-go.sh` proves it the same way. It also reports two
checks as honestly `unsupported` where the Go SDK's API design has no
equivalent surface to test — see [adapters/go/README.md](adapters/go/README.md).

The [Java adapter](adapters/java) found a **third** independent instance of the
same bug class in [`network.lightsail:stellar-sdk`](https://github.com/lightsail-network/java-stellar-sdk)`@6.0.0`
— except this one is **currently open**, not historical: `Asset.compareTo`
orders issuers by strkey text instead of raw bytes, today, in the current
release. Reported with a verified minimal reproduction before this was
documented anywhere public:
[lightsail-network/java-stellar-sdk#849](https://github.com/lightsail-network/java-stellar-sdk/issues/849).
`scripts/prove-detection-java.sh` asserts the current known-bad state and is
meant to start failing once upstream ships a fix, not pass forever — see
[adapters/java/README.md](adapters/java/README.md).

The [Python adapter](adapters/python) (`stellar-sdk` / py-stellar-base, a
genuinely independent pure-Python implementation) currently finds **no bug** —
every check with a real equivalent in this SDK passes, including both bug
classes the other three have each gotten wrong in some version. Worth stating
plainly as a real result, not a gap: see
[adapters/python/README.md](adapters/python/README.md).

## Indexer replay harness

Everything above tests whether an SDK decodes one value correctly. This also
covers something at the ledger level: whether an *indexer* extracts the
right facts when it processes a whole ledger. [`tripwire-replay`](crates/tripwire-replay)
builds minimal, structurally valid synthetic `LedgerCloseMeta` values from
the official `stellar-xdr` types, and `tripwire replay run` compares what an
indexer adapter reports it observed against what the manifest expects
(`pass`/`dropped`/`missing`) — see [the replay protocol](docs/replay-protocol.md).

Four entries so far, each exercising a different way an indexer can get a ledger
wrong. Three are tied to real `wallet-backend` sightings:

| Entry | Sighting | What a correct indexer must report |
|---|---|---|
| `captured-signed-payload-signer-ledger` | [wallet-backend#716](https://github.com/stellar/wallet-backend/issues/716) | A CAP-40 signed-payload signer added to an account, full strkey, not truncated to 32 bytes |
| `cap73-sac-trust-ledger` | [wallet-backend#731](https://github.com/stellar/wallet-backend/issues/731) | A trustline created by a Soroban `InvokeHostFunction` call (CAP-0073 SAC `trust()`) — not a `ChangeTrust` operation, so an indexer that dispatches on envelope operation type to decide what to look for misses it entirely |
| `cap67-classic-payment-transfer-event-ledger` | none (CAP-0067's own rationale) | A classic `Payment` of 2.5 USD, reported as `asset_transferred` from the SAC `transfer` event that protocol 23 puts on the operation's meta. The transaction has no Soroban meta, so an indexer that reads events only from Soroban transactions misses it |
| `captured-pubnet-claimed-sponsored-balance-ledger` | [wallet-backend#677](https://github.com/stellar/wallet-backend/issues/677) | Both accounts the claim's operation meta changes as `transaction_participant`s: the claimant, and the sponsor whose reserve the claim releases. The sponsor isn't named anywhere in the envelope, so an indexer that only reads participants from the envelope, or from a meta version it never receives, misses it |

The first entry doesn't invent a transaction: it wraps the exact same real
testnet transaction `captured-testnet-signed-payload-signer` carries (same
CAP-40 signed-payload signer, same ledger 4437357), inside a minimal real
ledger — a test asserts the embedded transaction's signer matches byte for
byte, not just that some transaction decodes. The second is wholly synthetic
(placeholder contract/account IDs), but independently decodes with the
official `stellar xdr decode` CLI as exactly what it claims: an
`invoke_host_function` operation whose ledger meta creates a `trustline`
entry, with no `change_trust` operation anywhere in the transaction — a test
asserts that too, not just that the expected observation exists. The same
invocation's meta also carries a `ContractDataEntry` write (a `Persistent`,
`Symbol`-keyed storage slot) and a `ContractCodeEntry` (the deployed wasm) —
CAP-0046-02, two ledger-entry types no earlier entry decoded at all. Neither
is required for `trust()` to succeed; they're there because nothing in this
project read either entry type before.

The third is also synthetic, and it is the only entry in the protocol-23 shape:
a CAP-0063 `LedgerCloseMetaV2` carrying CAP-0067 `TransactionMetaV4`. Its transfer
event is emitted by the real SAC contract ID for the asset on testnet (a test
recomputes it, and `stellar contract id asset` gives the same value). It also
carries a `fee` transaction event. Adding it turned up a real gap here:
the original `good-indexer.mjs` read only `LedgerCloseMeta::V1` and
`TransactionMeta::V3`, so it skipped this ledger without an error and the harness
reported a drop. It now reads every meta version.

The fourth is a real pubnet transaction, not a constructed one. It is transaction
`74484df6…` from ledger 59280000, one of the examples in a published sweep of 325
pubnet ledgers on #677. Its envelope and its whole per-transaction meta were read from
the [AWS public blockchain data lake](https://registry.opendata.aws/aws-public-blockchain/)
and embedded unchanged (see the entry's `source.detail` for the exact object and its
sha256). Only the ledger header and one-transaction tx set around them are synthetic.
A test recomputes the pubnet hash from the envelope and checks it against #677. It also
checks that the sponsor's `numSponsoring` drops from 14 to 12 in the operation meta, and
that the sponsor's key appears nowhere in the envelope. Run through wallet-backend's own
`ProcessLedger` pipeline, current `main` drops the sponsor, and changing only the function
#677 names makes it pass (see
[docs/wallet-backend-validation.md](docs/wallet-backend-validation.md), runs 4 and 5).
The same operation is also this project's only coverage of CAP-0023's
`ClaimClaimableBalanceOp`: its meta carries the full `ClaimableBalanceEntry`
(claimants, predicates, asset, amount) in a `State` change immediately
before the `Removed` key for the same balance ID, which a test and
`good-indexer.mjs` both match up to recover what the bare key alone can't
carry. (`CreateClaimableBalanceOp`, CAP-0023's other half, has its own
corpus entry, `create-claimable-balance-predicate-tree`, with an `And`/`Not`
predicate.)

The fifth is also synthetic and also protocol-23-shaped: a Soroban call into
a Stellar Asset Contract's `transfer()` with the destination passed as
`ScAddress::MuxedContract` (CAP-0084, protocol 30). Per the CAP's own Events
section, the resulting event's `topics` carry only the plain, unmuxed
contract address — the multiplexing ID moves into `data` as `to_muxed_id`
instead, the same demultiplexing CAP-0027 already requires for a muxed
G-account destination. Adding it required the same fix on the good indexer's
side as CAP-0027 did: read the ID out of `data`, not `topics`.

The sixth is synthetic and is the only entry with a non-empty
`LedgerCloseMetaV1.evicted_keys` — a field every other entry in this project
leaves at its zero value. It names a `ContractDataEntry` key as evicted
(CAP-0046-12 state archival), while its own transaction's
`ExtendFootprintTTLOp` separately changes a different, still-live entry's
`TtlEntry.live_until_ledger_seq` from 100,000 to 600,000 — eviction and
extension are opposite outcomes of the same TTL mechanism, deliberately not
entangled in one entry.

[`replay/reference-js/`](replay/reference-js) ships two reference indexers
proving the harness catches a real mistake, not just that it can print a
report: `good-indexer.mjs` derives the signer and trustline facts from the
ledger meta's entry changes alone, never the envelope's operation type, and
takes transfer events from wherever the meta version puts them. It counts every
account an operation changes as a participant. It reports all eleven correctly.
`broken-indexer.mjs` reproduces seven classes of bug, ten dropped observations
at once. It
truncates the CAP-40 signer to 32 bytes exactly as #716 described. It only
looks for a trustline change under a `ChangeTrust` operation's own code path,
exactly as #731 described, so it misses the one created via
`InvokeHostFunction`. And it reads contract events only from transactions
with Soroban meta, so it misses the classic payment's transfer. And it reads
participants from the envelope, the fee changes and the meta's V0 arm, as #677
describes, so the claimant is reported and the sponsor is not. And its
transfer-event parser never looks for `to_muxed_id`, so a transfer to a muxed
contract address reports the plain contract address but silently drops which
multiplexed ID it actually went to. And it has no code path at all for a
claimed claimable balance, so CAP-0023's fact is unreported too. And it has
no code path at all for `ContractData`/`ContractCode` entries (CAP-0046-02,
two drops) or for `evicted_keys`/`TtlEntry` changes (CAP-0046-12, two more).
`scripts/prove-detection-replay.sh` runs both in CI (`detection-replay`) and
requires the correct one to pass clean and the broken one to be caught on
all ten dropped observations, not just one.

## Linter

This project also includes a linter catching three ingestion mistakes.
[`linter/`](linter) is an ESLint plugin now covering all three:
missing depth/size caps on recursive structures, trusting an unvalidated
field (memo, muxed account, Soroban authorization tree) as a lookup key, and
deriving participants from the envelope instead of the meta.

The third rule (`participants-from-envelope`) was blocked for a while on a
real reason, not a shrug: a low-false-positive AST pattern for that specific
semantic mistake needed a real example to check it against, and an earlier
search found none. Research for the [per-CAP coverage manifest](docs/cap-coverage.md)
turned one up: a real, public, MIT-licensed Stellar effects-parsing library
whose operation-type dispatch table has no entry for `invokeHostFunction` at
all — the exact CAP-0073 shape wallet-backend#731 describes, just in a
different codebase. See [`linter/README.md`](linter/README.md#status) for
the full account, including why this isn't reported as a live bug in that
library (it's been dormant since 2023, before Soroban).

## Indexer-hardening guide

This also includes a field-by-field guide an indexer author can follow.
[`docs/indexer-hardening-guide.md`](docs/indexer-hardening-guide.md) covers
validated vs. unvalidated fields, depth/size caps, deriving participants
from the meta, and muxed/signed-payload handling — every specific claim
sourced, marked as a draft pending a core-or-platform-engineer review
before this goes anywhere official.

## Per-CAP coverage

The hardening guide tells indexer authors to check "what changed" against
every operation type any CAP allows to produce it — so
[`docs/cap-coverage.md`](docs/cap-coverage.md) holds this project to the
same standard, against itself. It's a real audit, fetched from the live
`stellar/stellar-protocol` CAP index rather than worked from memory: 17 CAPs
have real corpus/replay coverage (CAP-0033 only partly), 8 more are verified, read-in-depth gaps
(several already touching this project's own code — `TransactionPhase::V0` and
`StellarValueExt::Basic` are the only cases `tripwire-replay` ever builds), and the rest
are scoped out with a stated reason or flagged as not yet individually read, not silently
dropped.
`scripts/check-cap-coverage.sh` checks the "Covered" table's claimed entry
IDs against what the generators actually produce today, in CI.

## Try it

```sh
cargo run -p tripwire -- generate corpus          # writes corpus/manifest.json and corpus/entries/*.xdr
cargo run -p tripwire -- verify corpus --regen    # decodes, round-trips, and re-derives every expectation
(cd adapters/js && npm install)
cargo run -p tripwire -- run corpus -- node adapters/js/adapter.mjs
```

Test a specific SDK release by pointing `TRIPWIRE_SDK_DIR` at a directory that has it in `node_modules`.

The replay harness works the same way, on whole ledgers instead of single values:

```sh
cargo run -p tripwire -- replay generate replay-corpus
(cd replay/reference-js && npm install)
cargo run -p tripwire -- replay run replay-corpus -- node replay/reference-js/good-indexer.mjs     # PASS
cargo run -p tripwire -- replay run replay-corpus -- node replay/reference-js/broken-indexer.mjs   # DROP
```

## How it works

1. The generator builds each entry from the official [`stellar-xdr`](https://crates.io/crates/stellar-xdr) types. Expected values are computed in code, never typed by hand.
2. The corpus is language-neutral: raw XDR files and a JSON manifest ([checks](docs/checks.md)).
3. An **adapter** is any program that runs the corpus through one implementation using its public APIs and prints one JSON line per check ([protocol](docs/adapter-protocol.md)).
4. `tripwire run` compares what the adapter reports with the manifest and exits non-zero on a disagreement.

## Scope: what already exists

The official `stellar xdr` CLI decodes, encodes and compares XDR. If you only need to turn a blob into JSON, use it.

Tripwire does something different: it runs the same inputs through several independent implementations and reports where they disagree. A single-implementation test cannot find a bug that every user of that implementation shares, which is how a fix in one SDK went missing from the others.

## Roadmap

See [ROADMAP.md](ROADMAP.md) for what's done and what's next. Contributions are
welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Apache-2.0.
