# Validating the replay corpus against a real target indexer

The first two replay entries in this project each claim to reproduce a real indexer bug
(wallet-backend#716, wallet-backend#731). Until now that claim rested on reading
wallet-backend's source and reasoning about what it would do; it had never been checked
against wallet-backend's actual ingestion code. This records that check.

Runs 1–3 below used the two-entry corpus. Runs 4 and 5 use the four-entry corpus and
check a third bug, wallet-backend#677, which is still open: it is a drop on today's
`main`. The adapter doesn't map anything to `asset_transferred`, so
`cap67-classic-payment-transfer-event-ledger` (no wallet-backend sighting) drops in both
of those runs for that reason alone. Treat that row as unsupported, not as a finding.

## Setup

wallet-backend is [SDF's Go ingestion service](https://github.com/stellar/wallet-backend).
Its operation processors (`internal/indexer/processors/effects.go`,
`internal/indexer/processors/contracts/sac.go`) are plain, DB-independent Go types —
`ProcessOperation(ctx, opWrapper) ([]types.StateChange, error)` — so they can be driven
directly, without a database or worker pool.

Go's `internal/` package visibility rule means code outside the `wallet-backend` module
can't import `internal/indexer/...`. To call the real processors from an external probe
without touching wallet-backend's own logic, the probe lives inside a fork of the repo,
as a new, additive command: [`AyRenal/wallet-backend`](https://github.com/AyRenal/wallet-backend),
branch [`tripwire-adapter`](https://github.com/AyRenal/wallet-backend/tree/tripwire-adapter),
adding only `cmd/tripwire-adapter/main.go`. No file wallet-backend itself ships was
modified. Nothing was opened against, or pushed to, upstream `stellar/wallet-backend` —
all three branches below live solely on that fork.

The adapter speaks `docs/replay-protocol.md`'s JSON protocol. Per ledger, it:
1. Decodes the raw `LedgerCloseMeta`.
2. Builds an `ingest.LedgerTransaction` **positionally** from
   `xdr.LedgerCloseMeta`'s own public accessors (`TransactionEnvelopes()`,
   `TransactionResultPair(i)`, `TxApplyProcessing(i)`, `FeeProcessing(i)`), rather than
   via `ingest.NewLedgerTransactionReaderFromLedgerCloseMeta` — see "Deviation" below.
3. Wraps each operation in `processors.TransactionOperationWrapper` (a plain public
   struct) and calls both `EffectsProcessor.ProcessOperation` and
   `SACEventsProcessor.ProcessOperation` on it — the same two processors
   `internal/indexer/indexer.go` registers for live ingestion.
4. Maps the resulting `[]types.StateChange` to the replay protocol's two observation
   kinds (`signer_added`, `trustline_created`).

### Deviation: bypassing `ingest.LedgerTransactionReader`

go-stellar-sdk's high-level reader matches `TxProcessing` entries to envelopes by
re-hashing each envelope and looking up the result by the hash recorded in the meta's own
`transaction_hash` field. This project's synthetic replay entries deliberately zero that
field (`crates/tripwire-replay/src/entries.rs`: "not a real transaction hash; nothing here
checks it") — true for every real-ingestion decoder this project has written so far, but
not for this SDK's own reader, which does check it, and fails outright on these corpus
entries (`unknown tx hash in LedgerCloseMeta`).

The adapter works around this by constructing `ingest.LedgerTransaction` directly from
`xdr.LedgerCloseMeta`'s own accessors, pairing envelope `i` with `TxProcessing[i]`
positionally instead of by hash. This is only valid for ledgers with exactly one
transaction — true of every entry in this corpus today — and the adapter checks that
precondition and errors out if it's ever violated. A corpus entry with multiple
transactions would need a real `tx_hash` (dropping the "nothing checks it" shortcut) or a
different pairing strategy.

### Judgment call: signer-key and asset identity across wallet-backend's and tripwire's schemas

wallet-backend's `types.StateChange.SignerAccountID` is a `SignerKeyBytea` holding the
full raw strkey payload (including a CAP-40 signed-payload key's full structure); the
replay manifest's `SignerAdded.signer_key` is the canonical strkey string. The adapter
reports the canonical string and gates on whether wallet-backend's own `.Value()` would
accept it for storage (`signerKeyStorable`), rather than reimplementing that storage
encoding — so a `pass` here means "wallet-backend's real storage type would accept and
preserve this key," which is the fact #716 is actually about.

Similarly, wallet-backend's SAC trustline tracking identifies tokens by `TokenID`, a SAC
contract address — not the manifest's canonical `"CODE:ISSUER"` asset string. The adapter
does not translate one into the other; instead, it only reports a `trustline_created`
observation (built independently from the raw ledger-entry change, in the manifest's
`CODE:ISSUER` format) when the *real* processors' own `StateChange` output for that
operation already contains a `Trustline`/`Add` state change for the same account. This
keeps the observation's content accurate while still gating strictly on whether
wallet-backend's real detection logic fired — see `trustlineCreatedAccounts` in the
adapter source for the exact mechanism. An earlier draft that skipped this gate would have
reported `trustline_created` unconditionally from the raw ledger change, defeating the
entire point of the probe (it would have passed even at a commit with no SAC-trustline
detection at all); this was caught before any run and fixed.

## Results

All three runs below use the same two-entry corpus
(`captured-signed-payload-signer-ledger`, `cap73-sac-trust-ledger`) and the same command
shape:

```
tripwire replay run <corpus-dir> --json -- <adapter-binary>
```

### 1. Current `main` (`76194899`) — clean pass expected and observed

Fork branch: [`tripwire-adapter`](https://github.com/AyRenal/wallet-backend/tree/tripwire-adapter)
(commit `4be4b091`, built on wallet-backend `main` @ `76194899`).

```json
{
  "dropped": 0, "missing": 0, "pass": 2,
  "results": [
    {"ledger": "captured-signed-payload-signer-ledger", "status": "pass"},
    {"ledger": "cap73-sac-trust-ledger", "status": "pass"}
  ]
}
```

Both of the corpus's observations are detected and correctly stored by wallet-backend's
current processors.

### 2. Parent of PR #729, the #716 fix (`2a0a84ea`) — both observations drop

[PR #729](https://github.com/stellar/wallet-backend/pull/729) fixed wallet-backend#716
("CAP-40 signed-payload signer truncated/rejected on storage") by introducing
`SignerKeyBytea`. Its parent commit, `2a0a84ea12523b6c92e278c0c84b443041240095`, predates
that fix. (It also predates PR #734/#731, so the SAC-trustline drop below is
expected for an unrelated reason at this same commit — see run 3 for an isolated check.)

Fork branch: [`pre-716-fix`](https://github.com/AyRenal/wallet-backend/tree/pre-716-fix)
(commit `06b31145`).

```json
{
  "dropped": 2, "missing": 0, "pass": 0,
  "results": [
    {"ledger": "captured-signed-payload-signer-ledger", "status": "dropped"},
    {"ledger": "cap73-sac-trust-ledger", "status": "dropped"}
  ]
}
```

The signer observation drops because `types.AddressBytea.Value()` (the storage type in
use before PR #729) rejects any payload longer than 32 bytes — confirmed directly:
calling it with the corpus's actual CAP-40 key returns
`"...has a 40-byte key payload; the account_id column stores only 32-byte account/contract
keys"`. The trustline observation drops because `SACEventsProcessor.processCreatedTrustlines`
does not exist yet at this commit (confirmed by its absence from
`internal/indexer/processors/contracts/sac.go`), so no real `StateChange` is ever produced
for it, and the adapter's gate (see Judgment call, above) filters the candidate out.

### 3. Parent of PR #734, the #731 fix (`764a4f5b`) — isolates the trustline fix

[PR #734](https://github.com/stellar/wallet-backend/pull/734) fixed wallet-backend#731
("trustline created via SAC `trust()` invocation not detected") by adding
`processCreatedTrustlines`. Its parent, `764a4f5bcbff5abb0949d93da37f769063013ea0`, is
*after* PR #729 (the #716 fix already landed), so this run isolates #731 from #716: the
signer observation is expected to pass here, and only the trustline observation should
drop.

Fork branch: [`pre-731-fix`](https://github.com/AyRenal/wallet-backend/tree/pre-731-fix)
(commit `fef39bc7`).

```json
{
  "dropped": 1, "missing": 0, "pass": 1,
  "results": [
    {"ledger": "captured-signed-payload-signer-ledger", "status": "pass"},
    {"ledger": "cap73-sac-trust-ledger", "status": "dropped"}
  ]
}
```

Exactly as predicted: the signer fix (already landed) passes; the trustline fix (not yet
landed at this commit) drops.

### 4. Current `main` (`b6676f8f`) — #677 reproduces through the real ledger pipeline

wallet-backend#677: `participantsForMeta` reads `meta.Operations`, the V0 arm of the
`TransactionMeta` union. That arm is nil for V1–V4 meta, so an account changed only in
operation meta never becomes a transaction participant.

Fork branch: [`tripwire-adapter-677`](https://github.com/AyRenal/wallet-backend/tree/tripwire-adapter-677)
(commit `cf40c088`, the adapter on wallet-backend `main` @ `b6676f8f`).

For `transaction_participant`, the adapter doesn't call a single processor. It runs
wallet-backend's whole pipeline, `indexer.NewIndexer` + `indexer.ProcessLedger`, then
reports `IndexerBuffer.GetTransactionsParticipants()`, the set wallet-backend writes to
`transactions_accounts`. That is the same method the reproduction on #677 itself uses.
`ProcessLedger` matches envelopes to meta by hash, so this path doesn't need the
positional workaround above. It only works for an entry with a real transaction hash,
which the pubnet entry has. The manifest records no network, so the adapter tries
testnet and then pubnet; only the right network's hash matches.

```json
{
  "dropped": 2, "missing": 0, "pass": 3,
  "results": [
    {"ledger": "captured-signed-payload-signer-ledger", "status": "pass"},
    {"ledger": "cap73-sac-trust-ledger", "status": "pass"},
    {"ledger": "cap67-classic-payment-transfer-event-ledger", "status": "dropped"},
    {"ledger": "captured-pubnet-claimed-sponsored-balance-ledger", "status": "pass",
     "account_id": "GBRPHZ3YHXW5ADK3PHEC2SJMC4NDTLX6MA2O2I3KYDPCEXGKRAPLWGGR"},
    {"ledger": "captured-pubnet-claimed-sponsored-balance-ledger", "status": "dropped",
     "account_id": "GAYUSR2YAYWIDOXHJ37IKUOX2MLCBT4EVLXOU2G2VDB34TCWKSL3WC6H"}
  ]
}
```

(Trimmed: the observations are `transaction_participant`s for transaction `74484df6…`.)
The claimant is a participant because it is the envelope source. The sponsor, whose
account the claim's operation meta updates, is not. The cap67 drop is the unsupported
kind noted above.

### 5. `main` with only `participantsForMeta` changed — isolates #677

Fork branch: [`tripwire-adapter-677-fixed`](https://github.com/AyRenal/wallet-backend/tree/tripwire-adapter-677-fixed)
(commit `750939a3`). This is run 4's branch plus one commit that changes only
`participantsForMeta`, so it reads the operations of every meta version. It's a probe to
isolate the line, not a proposed upstream patch.

```json
{
  "dropped": 1, "missing": 0, "pass": 4,
  "results": [
    {"ledger": "captured-signed-payload-signer-ledger", "status": "pass"},
    {"ledger": "cap73-sac-trust-ledger", "status": "pass"},
    {"ledger": "cap67-classic-payment-transfer-event-ledger", "status": "dropped"},
    {"ledger": "captured-pubnet-claimed-sponsored-balance-ledger", "status": "pass",
     "account_id": "GBRPHZ3YHXW5ADK3PHEC2SJMC4NDTLX6MA2O2I3KYDPCEXGKRAPLWGGR"},
    {"ledger": "captured-pubnet-claimed-sponsored-balance-ledger", "status": "pass",
     "account_id": "GAYUSR2YAYWIDOXHJ37IKUOX2MLCBT4EVLXOU2G2VDB34TCWKSL3WC6H"}
  ]
}
```

With that one function changed, the sponsor's drop becomes a pass and nothing else
moves. wallet-backend's own `internal/indexer/processors` tests pass on this branch too.

One thing for whoever fixes #677, from reading the code (not exercised by this corpus):
`participantsForChanges` returns an error for any change type it doesn't list, and it
doesn't list `LedgerEntryRestored` (protocol 23). Today that never matters, because the
meta read returns nothing and fee changes don't contain restored entries. A fix that
passes operation meta through `participantsForChanges` as it is would make
`GetTransactionParticipants` return an error for a transaction whose operation meta
restores an entry.

## Reproducing

```
git clone --filter=blob:none https://github.com/AyRenal/wallet-backend
cd wallet-backend

# current main
git checkout tripwire-adapter
go build -o tripwire-adapter ./cmd/tripwire-adapter

# pre-#716-fix
git checkout pre-716-fix
go build -o tripwire-adapter ./cmd/tripwire-adapter

# pre-#731-fix
git checkout pre-731-fix
go build -o tripwire-adapter ./cmd/tripwire-adapter

# #677 on main @ b6676f8f, and with only participantsForMeta changed
git checkout tripwire-adapter-677
go build -o tripwire-adapter ./cmd/tripwire-adapter
git checkout tripwire-adapter-677-fixed
go build -o tripwire-adapter ./cmd/tripwire-adapter

# from stellar-tripwire, against a generated corpus directory:
./target/debug/tripwire replay run <corpus-dir> --json -- /path/to/tripwire-adapter
```

## What this confirms, and what it doesn't

This confirms the replay corpus's wallet-backend observations correspond to real, specific
lines in wallet-backend's own ingestion code, not just a plausible-sounding story: a clean pass on
current `main`, and an isolated drop at each bug's own pre-fix parent commit, using
wallet-backend's actual, unmodified `EffectsProcessor` and `SACEventsProcessor`.

For #716 and #731 it does not confirm anything about wallet-backend's live ingestion path
end-to-end (DB writes, batching, the worker pool), only the processors' in-memory
`StateChange` output, which is where both bugs originate. #677 goes further: runs 4 and 5
use the real `ProcessLedger` pipeline and its in-memory buffer, stopping short of the
database write. It also doesn't generalize past
single-transaction ledgers, per the Deviation section above.
