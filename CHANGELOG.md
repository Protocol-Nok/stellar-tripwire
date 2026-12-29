# Changelog

Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- Five new `tripwire-corpus` entries closing #14, #15, #16, #18, #20:
  `fee-bump-transaction-envelope` (CAP-0015, `TransactionEnvelope::TxFeeBump` with a fee
  source distinct from the inner transaction's), `tx-v0-envelope` (CAP-0019, the legacy
  `TransactionV0Envelope` whose source account is a bare `uint256`),
  `preconditions-v2-extra-signers` (CAP-0021, `PreconditionsV2` with ledger bounds, a min
  sequence number, min-seq-age/gap, and two extra signers), `path-payment-strict-send-multi-hop`
  (CAP-0024, routed through two intermediate assets instead of a direct hop), and
  `clawback-op-enabled-trustline` (CAP-0035, `SetTrustLineFlagsOp` enabling
  `TRUSTLINE_CLAWBACK_ENABLED_FLAG` then `ClawbackOp` against that trustline, in one
  transaction). None have a public sighting; all were flagged by this project's own
  per-CAP audit. `docs/cap-coverage.md`: all five CAPs move from "Verified gaps" to
  "Covered" (13 covered, 12 gaps remaining, up from 8/17).
- Ran the JS reference adapter against all five new entries: 17/17 checks pass.
- `tripwire-corpus` entry `sponsored-account-creation` (closes #19): the rest of CAP-0033
  beyond the ending already covered — `BeginSponsoringFutureReservesOp`, a sponsored
  `CreateAccountOp`, then `EndSponsoringFutureReservesOp`, checked at the operation-shape
  level only (a corpus entry carries no ledger state, so the resulting account's `ext`
  isn't checked here). `RevokeSponsorshipOp` and the sponsoring-ID extensions on
  trustline/offer/data/signer entries stay in `docs/cap-coverage.md`'s gap table.
- `tripwire-corpus` entry `muxed-contract-address` and `tripwire-replay` entry
  `cap84-muxed-contract-transfer-event-ledger` (closes #25, CAP-0084): `ScAddress::MuxedContract`
  as a bare value, plus a SAC `transfer` event to a muxed contract destination.
  `Observation::AssetTransferred` gains an optional `to_muxed_id` field (present only for
  this case; omitted, not `null`, otherwise — existing entries are unaffected). Per
  CAP-0084's own Events section (fetched and read directly, not assumed from the title):
  `topics` carry only the plain, unmuxed contract address, and the multiplexing ID moves
  into `data` as `to_muxed_id`, the same demultiplexing CAP-0027 already requires for a
  muxed G-account destination. `good-indexer.mjs` now reads it out of `data`.
  `broken-indexer.mjs` already dropped it for free (its `assetTransferred` copy never
  looked for `to_muxed_id`), so it's now a fifth proven bug; `scripts/prove-detection-replay.sh`
  requires all five drops.
- `docs/cap-coverage.md`: CAP-0015, CAP-0019, CAP-0021, CAP-0024, CAP-0035, and CAP-0084
  move to "Covered"; CAP-0033's gap row narrows to `RevokeSponsorshipOp` and the
  sponsoring-ID extensions on non-account entries (14 covered, 11 gaps, up from 8/17).
- `tripwire-corpus` entry `create-claimable-balance-predicate-tree` (closes #17, CAP-0023):
  `CreateClaimableBalanceOp` with an `And`/`Not` predicate tree. Plus a new `Observation`,
  `ClaimableBalanceClaimed`, wired into the existing real pubnet entry
  (`captured-pubnet-claimed-sponsored-balance-ledger`): its `ClaimClaimableBalanceOp`
  removes a real `ClaimableBalanceEntry`, matched against that same operation's own
  `State` change for the asset/amount the bare `Removed` key doesn't carry.
- `cap73-sac-trust-ledger` gains a `ContractDataEntry` write and a `ContractCodeEntry`
  (closes #21, CAP-0046-02), neither required for its `trust()` call to succeed but both
  real ledger-entry types that invocation's meta would carry. Two new `Observation`
  kinds, `ContractDataWritten`/`ContractCodeDeployed`. `good-indexer.mjs` gains a
  state-including code path for `ContractCodeEntry` specifically (it's as often merely
  *referenced*, unchanged, as it is created, unlike every classic entry type).
  `broken-indexer.mjs` dropped both for free (no code path at all for either type).
- New replay entry `evicted-contract-data-ledger` (closes #23, CAP-0046-12): the only
  entry with a non-empty `LedgerCloseMetaV1.evicted_keys` (every other entry leaves it at
  its zero value), naming a `ContractDataEntry` key as evicted, alongside an unrelated
  `ExtendFootprintTTLOp` extending a different, still-live entry's
  `TtlEntry.live_until_ledger_seq`. Two new `Observation` kinds,
  `ContractDataEvicted`/`ContractTtlExtended`. `minimal_ledger()` gains an
  evicted-keys-carrying variant, `minimal_ledger_with_evictions()`.
  `broken-indexer.mjs` dropped both for free too (no code path for either field).
- `docs/cap-coverage.md`: CAP-0023, CAP-0046-02, and CAP-0046-12 move to "Covered" (17
  covered, 8 gaps, up from 15/10). `docs/replay-protocol.md` documents all five new
  observation kinds. `scripts/prove-detection-replay.sh` now requires ten drops across
  seven classes of bug (up from six across five).

### Fixed
- The previous `Unreleased` entry above had accidentally deleted this file's `## [0.2.0]`
  header (an overly broad string match in the edit that added it). Restored here; no
  content was lost, since everything that belonged under `[0.2.0]` was still present,
  just unlabeled.

## [0.2.0]

### Added
- `docs/wallet-backend-validation.md` runs 4 and 5: wallet-backend#677 checked against
  wallet-backend's real `indexer.ProcessLedger` pipeline. On `main` @ `b6676f8f` the
  sponsor in `captured-pubnet-claimed-sponsored-balance-ledger` is missing from the
  participant set written to `transactions_accounts`. Changing only `participantsForMeta`
  makes it pass. Fork branches `tripwire-adapter-677` and `tripwire-adapter-677-fixed` on
  `AyRenal/wallet-backend`; nothing was pushed upstream.
- Replay entry `captured-pubnet-claimed-sponsored-balance-ledger`
  (wallet-backend#677, CAP-0033) and a new observation kind, `transaction_participant`.
  It wraps a real pubnet transaction, `74484df6…` in ledger 59280000, which claims a
  sponsored claimable balance. The claim releases the sponsor's reserve, so the operation
  meta updates the sponsor's account, though the envelope never names it. The envelope and
  the whole `TransactionResultMetaV1` were read from the AWS public blockchain data lake.
  They are stored unchanged under `crates/tripwire-replay/captured/` per ADR 0003, and only
  the ledger header and tx set are synthetic. Expected participants are derived from the
  decoded meta. A test pins the hash, sponsor and `numSponsoring` change to the values
  published on #677.
- `good-indexer.mjs` reports every account an operation of a successful transaction
  changes as a participant. `broken-indexer.mjs` gains a fourth bug, #677's V0-only meta
  read, and `scripts/prove-detection-replay.sh` requires the sponsor's drop.
- `docs/cap-coverage.md`: CAP-0033 is partly covered (a sponsorship ending). The gap rows
  for the rest of CAP-0033 and for CAP-0023 are narrowed to what is still missing.
- Replay entry `cap67-classic-payment-transfer-event-ledger` (CAP-0067) and a new
  observation kind, `asset_transferred`. It is the first entry in the protocol-23 shape: a
  CAP-0063 `LedgerCloseMetaV2` carrying `TransactionMetaV4`. A classic `Payment` of 2.5
  USD carries the SAC `transfer` event on its `OperationMetaV2.events`, with a `fee`
  transaction event and no Soroban meta. The emitting contract IDs are the real testnet
  SAC IDs (recomputed in a test, and matching `stellar contract id asset`). The existing
  two replay entries are byte-identical after the shared ledger-building helpers were
  factored out.
- `broken-indexer.mjs` has a third bug: it reads contract events only from transactions
  with Soroban meta, the assumption CAP-0067's rationale names. This drops the new entry.
  `scripts/prove-detection-replay.sh` now requires all three drops.
- `docs/replay-protocol.md` documents the three observation kinds and their field forms,
  and notes that entries mix `LedgerCloseMeta` versions. Closes #24.

- Corpus entry `soroban-auth-nested-address-credentials` (CAP-0046-11), the first entry to
  populate a `SorobanAuthorizationEntry`. It uses address credentials with a nonce of
  `i64::MIN` and the standard account signature shape (a vec of `{public_key, signature}`
  maps). The tree is `vault.deposit -> [token_a.transfer, strategy.invest ->
  token_b.transfer]`. Checked with `roundtrip` only. `SorobanAuthorizationEntry` is now a
  recognized `xdr_type` in the verifier and in all four adapters, and passes on each one's
  current SDK and on JS 17.2.0. Cross-checked with `stellar xdr decode`. The replay
  entry's own `auth` list is unchanged, so the bytes behind
  `docs/wallet-backend-validation.md`'s runs stay the same. Closes #22.
- `docs/wallet-backend-validation.md`: the replay corpus's two observations run against a
  real target indexer's actual, unmodified ingestion code for the first time — SDF's
  [`stellar/wallet-backend`](https://github.com/stellar/wallet-backend), the repo both
  bugs originate from. A probe added to a fork
  ([`AyRenal/wallet-backend`](https://github.com/AyRenal/wallet-backend), no upstream file
  touched) drives wallet-backend's real `EffectsProcessor`/`SACEventsProcessor` directly:
  clean pass on current `main`, isolated drop at each bug's own pre-fix parent commit
  (`2a0a84ea` for #716, `764a4f5b` for #731). Required bypassing
  `ingest.LedgerTransactionReader` (it matches transactions by re-hashing envelopes
  against a `transaction_hash` field this project's synthetic ledgers deliberately leave
  zeroed) in favor of positional construction from `xdr.LedgerCloseMeta`'s own accessors,
  valid for the single-transaction ledgers this corpus has today — see the doc for the
  full mechanism and two schema judgment calls (signer-key storability, SAC asset
  identity).

### Fixed
- `good-indexer.mjs` read only `LedgerCloseMeta::V1` and `TransactionMeta::V3`. It
  skipped any protocol-23 ledger without an error, which the new entry surfaced as a
  drop. It now reads LCM V0/V1/V2 and meta V0–V4, and takes contract events from
  `sorobanMeta` (V3) or each operation's meta (V4).
- README's per-CAP count was stale after the CAP-0046-11 entry; it now reads 7 covered,
  17 verified gaps.

## [0.1.6]

### Added
- `linter/`: third and final linter rule, `participants-from-envelope`.
  Flags an operation-type dispatch table (an object literal keyed by
  operation-type strings) looked up and called with no fallback for a type
  it doesn't cover — the CAP-0073/wallet-backend#731 shape, generalized.
  This was deferred earlier after a real search for a TypeScript example
  found nothing; research for `docs/cap-coverage.md` turned up a real,
  public, MIT-licensed Stellar effects-parsing library
  (`hawthorne-abendsen/tx-meta-effects-parser`) whose dispatch table has no
  `invokeHostFunction` key at all. Not reported as a live bug: the library
  has been dormant since 2023, predates Soroban support entirely, and is
  marked private in its own `package.json` — used here only as the real
  basis for the rule's pattern, with a verbatim excerpt in the rule's own
  test suite. Unlike the other two rules, the risky operation is recognized
  by name as well as by type annotation, which is what lets it flag that
  real plain-JavaScript example at all.
- `docs/cap-coverage.md`: a per-CAP coverage audit, fetched from the real
  `stellar/stellar-protocol` CAP index rather than worked from memory. Five
  CAPs have real corpus/replay coverage; 18 more are real, read-in-depth
  gaps (several touching this project's own code, e.g. `evicted_keys` and
  `SorobanAuthorizationEntry` are fields tripwire-replay already sets,
  always empty); the rest are scoped out with a stated reason or flagged as
  not yet individually read. Caught two title-vs-content surprises along
  the way: CAP-0087's title suggests a new signer type but its XDR diff is
  only a cost-accounting enum addition, and CAP-0046-06 (the SAC interface
  CAP-0073 extends) carries no XDR of its own at all.
  `scripts/check-cap-coverage.sh` checks the "Covered" table's claimed
  entry IDs against what `tripwire generate`/`replay generate` actually
  produce, wired into CI so a renamed or removed entry fails the build.
- Indexer replay harness (`tripwire-replay`, `tripwire replay generate|verify|run`):
  a different kind of check from the SDK-level `run`. An
  indexer adapter reads a corpus of whole, synthetic-but-structurally-valid
  `LedgerCloseMeta` values (built from the official `stellar-xdr` types —
  `GeneralizedTransactionSet`, `LedgerHeader`, per-operation
  `TransactionMeta`, `LedgerEntryChange`) and reports the facts it extracted
  per ledger; `tripwire replay run` compares that against what the manifest
  expects (`pass`/`dropped`/`missing`). See `docs/replay-protocol.md`.
  The first entry wraps the *same* real captured testnet transaction as
  `captured-testnet-signed-payload-signer` (verified by test to carry the
  identical signer, not just similar bytes) in a minimal real ledger, so the
  replay harness is tested against real network data from its first entry,
  not only synthetic ledgers.
  `replay/reference-js/` ships two reference indexers proving the harness
  actually catches a dropped fact, not just that it can print a report: one
  correct, and one (`broken-indexer.mjs`) reproducing wallet-backend#716's
  exact bug — storing/reporting only a signed-payload signer's 32-byte
  `ed25519` portion and silently discarding its payload.
  `scripts/prove-detection-replay.sh` asserts both outcomes in CI
  (`detection-replay`).
- Second replay entry, `cap73-sac-trust-ledger`, independent of the first
  (wholly synthetic, not derived from the captured transaction): reproduces
  wallet-backend#731 — a trustline created by a Soroban `InvokeHostFunction`
  call into the Stellar Asset Contract's `trust()` (CAP-0073), which has no
  `ChangeTrust` operation anywhere in the transaction. A test asserts the
  operation really is `InvokeHostFunction` while the expected observation is
  the trustline creation, so the entry actually exercises the envelope-vs-
  meta mismatch the sighting describes, not just a shape that happens to
  decode; cross-checked independently with the official `stellar xdr decode`
  CLI. `good-indexer.mjs` now derives this fact from the entry changes alone;
  `broken-indexer.mjs` now also reproduces #731 by dispatching on the
  envelope's operation type (only ever looking for a trustline change under
  `ChangeTrust`), alongside its existing CAP-40 truncation bug.
  `scripts/prove-detection-replay.sh` asserts both of its drops.
- Python adapter for `stellar-sdk` (`adapters/python`), a genuinely
  independent pure-Python XDR implementation. Finds no bug: every check with
  a real equivalent in this SDK passes, including the asset-ordering bug
  class Go and Java have each gotten wrong in some version — verified
  empirically, not assumed from reading its source. One check
  (`muxed_id_input`) is honestly `unsupported` for a Python-specific reason:
  the relevant parameter is type-hinted `int`, but Python doesn't enforce
  that at runtime, so a string is accepted and only fails later with an
  unrelated `TypeError`, not a real validation path.
- Investigated a Rust SDK adapter properly this time: searched crates.io,
  checked four candidates' dependency graphs and one's source against the
  official crate's (diffed, near-identical). None are independent and
  current; two depend on `stellar-xdr` directly, one is a republish, two are
  abandoned since 2019/2021 (predate Soroban and CAP-40 entirely). Recorded
  as a real finding in `ROADMAP.md`, not left as an unexplained gap.
- `linter/`: second rule, `unvalidated-field-as-key`, flagging a memo, muxed
  account, or Soroban authorization value used directly as a lookup key with
  no canonicalization first. Built on a named allow-list of unvalidated
  fields. The third rule (`participants-from-envelope`) stays deferred
  after a real GitHub code search for a TypeScript instance of the bug
  came up empty; see `linter/README.md`'s Status section.
- `docs/indexer-hardening-guide.md`: a field-by-field guide (validated vs.
  unvalidated fields, depth/size caps, participants from meta not the
  envelope, muxed/signed-payload handling, a checklist). Every specific
  claim sourced to a sibling SDK's stated understanding of the network
  rule, Stellar's developer docs, or a public sighting; secondary claims
  not verified against `stellar-core`'s own source are marked inline.
  Marked as a draft pending a core-or-platform-engineer review.

## [0.1.5]

### Added
- Go adapter for `github.com/stellar/go-stellar-sdk` (`adapters/go`), the
  actively maintained Go SDK module (`github.com/stellar/go` is deprecated).
  Catches a real historical bug: `v0.7.1`'s `xdr.NewPoolId` ordered assets by
  strkey text instead of raw bytes, the same class of bug as
  js-stellar-sdk#1766, fixed in `v0.7.2` (PR #5974). Proven the same way as
  the JS adapter: `scripts/prove-detection-go.sh`, wired into CI as
  `detection-go`. Two checks report honestly as `unsupported` where the Go
  SDK's API has no equivalent surface — see `adapters/go/README.md`.
- `linter/`: `eslint-plugin-stellar-ingestion`, an ESLint
  plugin with one rule so far, `missing-depth-cap` (flags recursion on an
  `ScVal` or authorization-tree-shaped parameter with no depth/size guard).
  Not yet published to npm; install from source (see `linter/README.md`).
- Java adapter for `network.lightsail:stellar-sdk` (`adapters/java`), the
  actively maintained Java SDK (GitHub redirects `stellar/java-stellar-sdk`
  here). Found and reported a third, independent instance of the same asset-
  ordering bug class as js-stellar-sdk#1766 and go-stellar-sdk's pre-`0.7.2`
  `Asset.LessThan` — except this one is **currently open**, not historical:
  `Asset.compareTo` in the current release (`6.0.0`) orders issuers by strkey
  text instead of raw bytes. Filed as
  [lightsail-network/java-stellar-sdk#849](https://github.com/lightsail-network/java-stellar-sdk/issues/849)
  with a verified minimal reproduction before this was documented anywhere
  public. `scripts/prove-detection-java.sh` asserts the current known-bad
  state and is meant to start failing once upstream ships a fix — see
  `adapters/java/README.md`.

### Changed
- **Breaking CLI change**: `tripwire run`'s adapter command now goes after a
  literal `--` (`tripwire run <dir> [--json] -- <cmd>`), not after `--adapter`.
  Second fix to the same underlying design problem: dropping
  `allow_hyphen_values` in `0.1.2` fixed `--json` being swallowed, but broke
  the opposite case — `tripwire run dir --adapter java -jar x.jar` rejected
  `-jar` as an unrecognized flag, discovered while wiring up the Java adapter.
  The `--` separator removes the ambiguity entirely rather than trading one
  edge case for another; see `crates/tripwire-cli/tests/cli.rs` for both
  regression tests side by side.

## [0.1.4]

### Added
- First captured corpus entry: `captured-testnet-signed-payload-signer`, a real
  CAP-40 signed-payload signer from Stellar testnet (ledger 4437357, the exact
  ledger wallet-backend#716 names), checked in verbatim. See ADR 0003.

## [0.1.3]

### Fixed
- The Windows release asset's `.sha256` sidecar had a trailing `\r` in its
  filename field (PowerShell's `Out-File` writes CRLF), so `sha256sum -c`
  under Git Bash failed with "No such file or directory" looking for a file
  literally named `...zip\r`. Found by stellar-tripwire-action's own CI on
  its first real Windows run. Fixed by writing the sidecar with an explicit
  LF via `[System.IO.File]::WriteAllText`, matching the Unix step.

## [0.1.2]

### Fixed
- `tripwire run <dir> --adapter <cmd> --json` silently swallowed `--json` into
  the adapter command instead of parsing it as a flag, because `--adapter` was
  defined with `allow_hyphen_values(true)`. The adapter then received `--json`
  as its corpus-directory argument and crashed. Found by
  stellar-tripwire-action's own CI running the exact invocation its README
  documents. `--json` and `--adapter` now parse correctly in either order;
  regression-tested in `crates/tripwire-cli/tests/cli.rs`, which fails against
  the old code and passes against the fix (verified both ways before this was
  committed, not just after).

## [0.1.1] - first published release

### Added
- Corpus generator and verifier, with four entries tied to public SDK/indexer bugs.
- `tripwire` CLI (`generate`, `verify`, `run`).
- JS adapter for `@stellar/stellar-sdk`, using its high-level APIs.
- CI job that proves detection against a pre-fix SDK release.
- Prebuilt binaries: Linux x86_64, macOS arm64, Windows x86_64.

### Note
- `v0.1.0` was tagged but its release workflow never completed: the
  `x86_64-apple-darwin` runner queued 30+ minutes while every other target
  finished in under 5, so the release job (which needed all four) never ran.
  No release was ever published at that tag. Fixed by dropping that target
  (see `ROADMAP.md`) and publishing `v0.1.1` instead.
