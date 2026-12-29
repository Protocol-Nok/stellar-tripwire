#!/usr/bin/env node
// A correct reference indexer for the stellar-tripwire replay harness.
//
//   node good-indexer.mjs <corpus-dir>
//
// Protocol: docs/replay-protocol.md. Derives facts from the ledger meta, never the
// envelope, per the indexer-hardening guide's own advice -- reports the full strkey for
// every signer, whatever its length, instead of assuming a fixed size, and finds a
// trustline creation from the entry changes alone, regardless of which operation type
// produced it (so a Soroban InvokeHostFunction call creating one via CAP-0073 is caught
// the same as a classic ChangeTrust operation). It reads every LedgerCloseMeta and
// TransactionMeta version it knows, not only the latest one it was written against: a
// protocol-23 ledger (CAP-0063's LedgerCloseMetaV2 carrying CAP-0067's TransactionMetaV4)
// moves both the operations and the contract events, and an indexer pinned to V1/V3 skips
// that ledger without an error. And it takes contract events from wherever the meta
// version puts them, never only from Soroban transactions, because since CAP-0067 a
// classic Payment emits a SAC `transfer` event too. Transaction participants come from
// the operation meta too: an operation can change an account the envelope never names
// (a sponsor whose reserve is released, for one), and only the meta shows it. And it
// reads `to_muxed_id` out of a transfer event's `data` map (CAP-0084) when the
// destination is a muxed contract address, the same way it already has to for a muxed
// G-account destination -- the event's `topics` carry only the plain, unmuxed address.
// And it matches a CAP-0023 claimed balance's `Removed` key against that same
// operation's own State/Updated/Created change to recover the asset and amount the bare
// key doesn't carry. And it has a code path for Soroban's own per-contract storage
// (CAP-0046-02's `ContractDataEntry`/`ContractCodeEntry`), a ledger-entry type no amount
// of operation-type dispatch finds, since every Soroban call is `InvokeHostFunction`. And
// it reads `LedgerCloseMeta`'s own `evictedKeys` (ledger-level, not per-transaction) and
// `TtlEntry` changes, for CAP-0046-12 state archival.

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(path.join(path.dirname(fileURLToPath(import.meta.url)), 'x.js'));
const { xdr, StrKey, SignerKey, scValToNative } = require('@stellar/stellar-sdk');

// The per-transaction results and meta of every LedgerCloseMeta version: V0 and V1 carry
// TransactionResultMeta, V2 (CAP-0063) carries TransactionResultMetaV1. Both have the
// same `result` pair and name the meta txApplyProcessing.
function transactionResultMetas(lcm) {
  const ledger = lcm.v0 ?? lcm.v1 ?? lcm.v2;
  if (!ledger) throw new Error(`unknown LedgerCloseMeta arm ${lcm.type}`);
  return ledger.txProcessing;
}

// CAP-0046-12: ledger-level, not per-transaction -- V0 has no evictedKeys field at all.
function evictedKeys(lcm) {
  const ledger = lcm.v0 ?? lcm.v1 ?? lcm.v2;
  if (!ledger) throw new Error(`unknown LedgerCloseMeta arm ${lcm.type}`);
  return ledger.evictedKeys ?? [];
}

// The account a ledger-entry change touches, if it's an account entry. A removed entry
// (an account merge) carries only its key.
function changedAccount(change) {
  const entry = change.created ?? change.updated ?? change.state ?? change.restored;
  if (entry) {
    return entry.data.type === 'account'
      ? StrKey.encodeEd25519PublicKey(Buffer.from(entry.data.account.accountId.ed25519.value))
      : null;
  }
  const key = change.removed;
  return key?.type === 'account'
    ? StrKey.encodeEd25519PublicKey(Buffer.from(key.account.accountId.ed25519.value))
    : null;
}

const SUCCESS = new Set(['txSuccess', 'txFeeBumpInnerSuccess']);

// Operation metas plus every contract event of one transaction, from whichever arm the
// meta uses. V3 puts events only in sorobanMeta (it assumed only Soroban emits them);
// V4 (CAP-0067) puts each operation's events on that operation, including a classic one.
function operationsAndEvents(meta) {
  if (meta.operations) return { operations: meta.operations, events: [] }; // V0
  const arm = meta.v1 ?? meta.v2 ?? meta.v3 ?? meta.v4;
  if (!arm) throw new Error(`unknown TransactionMeta arm ${meta.type}`);
  const events = meta.v4
    ? arm.operations.flatMap((op) => op.events)
    : (arm.sorobanMeta?.events ?? []);
  return { operations: arm.operations, events };
}

// A CAP-0067 / SEP-41 transfer event: topics [transfer, from, to, asset], data either the
// i128 amount or (with a memo or muxed destination) a map holding it under `amount`. When
// `to` is a muxed contract address (CAP-0084), topics still carry only the plain, unmuxed
// contract address -- the multiplexing ID is in `data` as `to_muxed_id` instead, the same
// demultiplexing CAP-0027 already requires for a muxed G-account destination. Reports the
// asset string the event carries; checking the emitting contract is the SAC for that asset
// is a separate concern this reference indexer leaves out.
function assetTransferred(event) {
  if (event.type.name !== 'contract') return null;
  const { topics, data } = event.body.v0;
  if (topics.length !== 4) return null;
  if (topics[0].sym === undefined || scValToNative(topics[0]) !== 'transfer') return null;
  if (topics[1].address === undefined || topics[2].address === undefined) return null;
  if (topics[3].str === undefined) return null;
  const native = scValToNative(data);
  const amount = typeof native === 'bigint' ? native : native?.amount;
  if (typeof amount !== 'bigint') return null;
  const toMuxedId = typeof native === 'object' && native?.to_muxed_id !== undefined
    ? native.to_muxed_id.toString()
    : undefined;
  return {
    kind: 'asset_transferred',
    from: scValToNative(topics[1]),
    to: scValToNative(topics[2]),
    asset: String(scValToNative(topics[3])),
    amount: amount.toString(),
    ...(toMuxedId !== undefined ? { to_muxed_id: toMuxedId } : {}),
  };
}

// Canonical CODE:ISSUER form for a credit asset, "native" for XLM. Takes the ledger
// meta's own TrustLineAsset, never anything from the operation envelope.
function canonicalAsset(trustLineAsset) {
  if (trustLineAsset.type === 'assetTypeNative') return 'native';
  const an4 = trustLineAsset.alphaNum4;
  const an12 = trustLineAsset.alphaNum12;
  const alphaNum = an4 ?? an12;
  const code = Buffer.from(alphaNum.assetCode.value).toString('ascii').replace(/\0+$/, '');
  const issuer = StrKey.encodeEd25519PublicKey(Buffer.from(alphaNum.issuer.ed25519.value));
  return `${code}:${issuer}`;
}

const corpus = process.argv[2];
if (!corpus) {
  console.error('usage: good-indexer.mjs <corpus-dir>');
  process.exit(2);
}

const emit = (o) => process.stdout.write(JSON.stringify(o) + '\n');
emit({ indexer: 'reference-js-good', version: '0.1.0' });

const manifest = JSON.parse(fs.readFileSync(path.join(corpus, 'manifest.json'), 'utf8'));
for (const entry of manifest.entries) {
  const bytes = fs.readFileSync(path.join(corpus, entry.file));
  const observations = [];
  try {
    const lcm = xdr.LedgerCloseMeta.fromXDR(bytes);
    for (const key of evictedKeys(lcm)) {
      if (key.type !== 'contractData') continue; // the only evicted-entry shape this harness tests
      const cd = key.contractData;
      observations.push({
        kind: 'contract_data_evicted',
        contract: StrKey.encodeContract(Buffer.from(cd.contract.contractId.value)),
        key: cd.key.sym !== undefined ? cd.key.sym.toString() : `<${cd.key.type}>`,
      });
    }
    for (const trm of transactionResultMetas(lcm)) {
      const { operations, events } = operationsAndEvents(trm.txApplyProcessing);
      const txHash = Buffer.from(trm.result.transactionHash.value).toString('hex');
      const succeeded = SUCCESS.has(trm.result.result.result.type);
      const participants = new Set();
      for (const opMeta of operations) {
        for (const change of opMeta.changes) {
          // Any account entry an operation of a successful transaction changes makes that
          // account a participant, named in the envelope or not.
          const account = changedAccount(change);
          if (account && succeeded) participants.add(account);

          // CAP-0046-02: a contract's own ContractCodeEntry is as often merely
          // *referenced* (State, unchanged -- the usual case once a contract is already
          // deployed) as it is Created, unlike every classic entry type below. Checked
          // ahead of the `created`/`updated`-only entryData below, and on its own, so a
          // State-only change isn't skipped by the `continue` that follows.
          const codeEntry = (change.state ?? change.created ?? change.updated)?.data;
          if (codeEntry?.type === 'contractCode') {
            observations.push({
              kind: 'contract_code_deployed',
              hash: Buffer.from(codeEntry.contractCode.hash.value).toString('hex'),
            });
          }

          // Derived from the ledger meta's entry changes, not from the envelope's
          // operation type -- see docs/indexer-hardening-guide.md, section 3. This is
          // what catches a trustline created by a Soroban InvokeHostFunction call
          // (CAP-0073 SAC trust()) just as well as one from a ChangeTrust operation --
          // the code below never looks at which operation type ran.
          const entryData = change.updated ?? change.created;
          if (!entryData) continue;

          if (entryData.data.type === 'account') {
            const account = entryData.data.account;
            const accountId = StrKey.encodeEd25519PublicKey(Buffer.from(account.accountId.ed25519.value));
            for (const signer of account.signers) {
              // The full strkey, whatever its length -- a signed-payload signer can be
              // up to 100 bytes, not the 32 a plain G-address needs. See section 4.
              observations.push({
                kind: 'signer_added',
                account_id: accountId,
                signer_key: SignerKey.encodeSignerKey(signer.key),
              });
            }
          } else if (entryData.data.type === 'trustline' && change.type === 'ledgerEntryCreated') {
            const trustLine = entryData.data.trustLine;
            observations.push({
              kind: 'trustline_created',
              account_id: StrKey.encodeEd25519PublicKey(Buffer.from(trustLine.accountId.ed25519.value)),
              asset: canonicalAsset(trustLine.asset),
            });
          } else if (entryData.data.type === 'contractData') {
            // CAP-0046-02: Soroban's own per-contract storage, a ledger-entry type
            // distinct from every classic one above -- no operation-type dispatch can
            // find this, since InvokeHostFunction covers every Soroban call.
            const cd = entryData.data.contractData;
            observations.push({
              kind: 'contract_data_written',
              contract: StrKey.encodeContract(Buffer.from(cd.contract.contractId.value)),
              key: cd.key.sym !== undefined ? cd.key.sym.toString() : `<${cd.key.type}>`,
              durability: cd.durability.name,
            });
          } else if (entryData.data.type === 'ttl') {
            // CAP-0046-12: Created/Updated only, deliberately not change.state above --
            // the fact worth reporting is the new live-until value, not the unchanged
            // "before" snapshot a State-only change on this same key also carries.
            const ttl = entryData.data.ttl;
            observations.push({
              kind: 'contract_ttl_extended',
              key_hash: Buffer.from(ttl.keyHash.value).toString('hex'),
              live_until_ledger_seq: String(ttl.liveUntilLedgerSeq),
            });
          }
        }

        // CAP-0023: a ClaimClaimableBalanceOp removes the entry by key alone, which
        // carries no asset or amount -- those are only in the State/Updated/Created
        // change for the same balance ID, in the same operation's meta.
        const claimedBalances = new Map();
        for (const change of opMeta.changes) {
          const entryData = change.updated ?? change.created ?? change.state;
          if (entryData?.data?.type !== 'claimableBalance') continue;
          const cb = entryData.data.claimableBalance;
          const id = Buffer.from(cb.balanceId.v0.value).toString('hex');
          claimedBalances.set(id, { asset: canonicalAsset(cb.asset), amount: cb.amount.toString() });
        }
        for (const change of opMeta.changes) {
          if (change.removed?.type !== 'claimableBalance') continue;
          const id = Buffer.from(change.removed.claimableBalance.balanceId.v0.value).toString(
            'hex',
          );
          const cb = claimedBalances.get(id);
          if (cb) observations.push({ kind: 'claimable_balance_claimed', balance_id: id, ...cb });
        }
      }
      for (const event of events) {
        const transfer = assetTransferred(event);
        if (transfer) observations.push(transfer);
      }
      for (const account of participants) {
        observations.push({ kind: 'transaction_participant', transaction_hash: txHash, account_id: account });
      }
    }
  } catch {
    // A ledger this indexer can't process at all: report nothing for it. The harness
    // treats an entry with no output line as "missing" for every observation it expected.
  }
  emit({ ledger: entry.id, observations });
}
