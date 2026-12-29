# Replay protocol

A **replay harness** checks whether an *indexer* extracts the right facts from a whole
ledger -- not whether an SDK decodes one value, which `docs/adapter-protocol.md` covers.
An **indexer adapter** is any program that reads the replay corpus and reports what it
observed.

```
tripwire replay run <corpus-dir> [--json] -- <indexer-cmd>
```

Same `--` convention as `tripwire run`, for the same reason: the indexer command can
contain its own flags. The corpus directory is appended as its last argument.

## What the indexer adapter receives

The corpus directory, containing `manifest.json` and `entries/*.xdr` -- one raw
`LedgerCloseMeta` file per entry. The adapter reads `manifest.json` itself, decodes each
`entries/<id>.xdr` with its own ingestion logic (the same code path a real deployment
would use), and reports what it extracted.

Entries aren't all the same `LedgerCloseMeta` version. Some are `V1` with
`TransactionMeta::V3`. `cap67-classic-payment-transfer-event-ledger`,
`captured-pubnet-claimed-sponsored-balance-ledger`, and
`cap84-muxed-contract-transfer-event-ledger` are `V2` (CAP-0063) with
`TransactionMeta::V4` (CAP-0067), the shape a protocol-23 node emits; the pubnet one
carries a real transaction's meta unchanged. An adapter that handles only one version will
show the other entries as `missing`, and that is a real finding about the indexer.

## Output

One JSON object per line on stdout.

1. First line, exactly once:

   ```json
   {"indexer": "reference-js", "version": "0.1.0"}
   ```

2. Then one line per ledger entry it processed:

   ```json
   {"ledger": "captured-signed-payload-signer-ledger", "observations": [{"kind": "signer_added", "account_id": "G...", "signer_key": "P..."}]}
   ```

   `observations` lists every fact the indexer's own logic extracted from that ledger, in
   whatever order. An observation the manifest expects but the adapter's list doesn't
   contain is reported `dropped`, not failed silently.

## Observation kinds

A closed set, matched by exact structural equality, so field values must use these forms:

| `kind` | Fields | Notes |
|---|---|---|
| `signer_added` | `account_id`, `signer_key` | Both strkeys. `signer_key` can be a long `P...` CAP-0040 signed-payload key; report it in full |
| `trustline_created` | `account_id`, `asset` | `asset` is `CODE:ISSUER`, or `native`. Counts whichever operation created it, including a Soroban `InvokeHostFunction` (CAP-0073) |
| `asset_transferred` | `from`, `to`, `asset`, `amount`, `to_muxed_id` (optional) | `from`/`to` are strkeys, `asset` is `CODE:ISSUER` or `native`, and `amount` is a decimal integer string in stroops. Since CAP-0067 a classic operation reports this as a `transfer` contract event on its own operation meta, with no Soroban meta in the transaction. `to_muxed_id` is present only when the destination is a muxed contract address (CAP-0084): `to` stays the plain, unmuxed contract address found in `topics`, and `to_muxed_id` is the multiplexing ID (decimal `u64`) CAP-0084 moves into `data` instead — present or absent, never any other value, so an entry without it must omit the field, not send `null` |
| `transaction_participant` | `transaction_hash`, `account_id` | `transaction_hash` is the lowercase hex hash from the result pair, `account_id` a strkey. Every account whose account entry an operation of a successful transaction changes, whether or not the envelope names it |
| `claimable_balance_claimed` | `balance_id`, `asset`, `amount` | `balance_id` is lowercase hex of the `Hash` inside `ClaimableBalanceIdTypeV0`, `asset` is `CODE:ISSUER` or `native`, `amount` a decimal integer string in stroops. A `ClaimClaimableBalanceOp` (CAP-0023) removes the entry by key alone; `asset`/`amount` only exist in the same operation's own `State`/`Updated`/`Created` change for that balance ID, immediately before the `Removed` key |
| `contract_data_written` | `contract`, `key`, `durability` | `contract` is a `C...` strkey, `key` the canonical display of the `ScVal` key (a `Symbol`'s text), `durability` is `persistent` or `temporary`. CAP-0046-02: Soroban's own per-contract storage, a ledger-entry type no operation-type dispatch finds, since every Soroban call is `InvokeHostFunction` |
| `contract_code_deployed` | `hash` | Lowercase hex of the `ContractCodeEntry`'s wasm `hash`. CAP-0046-02. Often a `State` change (the code already deployed, merely referenced), not `Created`/`Updated` like every classic entry type above |
| `contract_data_evicted` | `contract`, `key` | Same field shapes as `contract_data_written`. CAP-0046-12: a `ContractDataEntry` key named in `LedgerCloseMeta`'s own `evicted_keys` -- a ledger-level field, not per-transaction, that every other entry in this project leaves empty |
| `contract_ttl_extended` | `key_hash`, `live_until_ledger_seq` | `key_hash` is lowercase hex of the `Hash` inside a `TtlEntry`, `live_until_ledger_seq` a decimal integer string. CAP-0046-12: an `ExtendFootprintTTLOp`/`RestoreFootprintOp` changing a still-live entry's TTL -- the opposite outcome from `contract_data_evicted`, not a view of the same entry |

## Comparison

For each entry, the harness checks whether every observation the manifest expects for it
appears (by exact structural equality) in the reported list:

| status | meaning |
|---|---|
| `pass` | the expected observation is in the indexer's reported list |
| `dropped` | the indexer reported something for this ledger, but not this observation -- the shape was mishandled or silently dropped |
| `missing` | the indexer reported nothing at all for this ledger (crashed, skipped it, or never emitted a line for it) |

## Exit code

Non-zero if any observation is `dropped` or `missing`.

## Rules for indexer adapters

- **Use your real ingestion path.** The point is to find what your actual pipeline does
  with rare shapes, not a hand-rolled parser written just to pass this.
- **Derive from the ledger meta, not the envelope**, per
  [the hardening guide](indexer-hardening-guide.md#3-participants-from-meta-not-from-the-envelope) --
  an adapter that reads the envelope to decide what to look for defeats the point of a
  replay harness built to catch exactly that mistake.
- **A crash is a result.** If your indexer can't process an entry, print nothing for it
  and exit normally if you can; the harness reports a ledger with no output line as
  `missing` for every observation it expected.
