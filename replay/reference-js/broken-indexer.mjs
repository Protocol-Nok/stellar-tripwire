#!/usr/bin/env node
// A deliberately broken reference indexer, reproducing four independent bugs:
//
// - wallet-backend#716 (CAP-0040): for a signed-payload signer, it stores/reports only
//   the 32-byte ed25519 portion in the shape a plain Ed25519 signer needs, silently
//   discarding the payload.
// - wallet-backend#731 (CAP-0073): it only looks for a trustline change under a
//   ChangeTrust operation's own code path -- dispatching on the envelope's operation
//   type, exactly the mistake docs/indexer-hardening-guide.md section 3 warns against.
//   A trustline created by a Soroban InvokeHostFunction call into the Stellar Asset
//   Contract's trust() is real on the ledger but has no matching code path here, so it's
//   silently missed.
// - CAP-0067: it reads contract events only from a transaction that has Soroban meta --
//   the assumption CAP-0067's own design rationale names ("TransactionMetaV3 assumed
//   events would only be emitted for Soroban"). Since protocol 23 a classic Payment of a
//   credit asset emits a SAC `transfer` event on its operation meta with no Soroban meta
//   at all, so the transfer is silently missed.
// - wallet-backend#677: it collects transaction participants from the envelope source,
//   the fee changes, and a meta helper that reads `operations` -- the V0 arm of the
//   TransactionMeta union, set only on version-0 meta. On V1-V4 meta that arm is absent,
//   the helper returns nothing, and an account changed only in operation meta (a sponsor
//   whose reserve a claimed claimable balance releases) is never a participant.
// - CAP-0084: its transfer-event parser never looks for `to_muxed_id` in `data`, so a
//   transfer to a muxed contract address reports the plain contract address but silently
//   drops which multiplexed ID it actually went to -- the same class of mistake as the
//   CAP-0040 bug above, just one CAP later and one field over.
// - CAP-0023: it never looks for a ClaimableBalance entry change at all, so a
//   ClaimClaimableBalanceOp's removed entry (the pubnet #677 ledger has one) is silently
//   unreported -- it has no code path for this ledger-entry type, the same class of gap
//   as the CAP-0073 trustline bug, just a different entry type.
// - CAP-0046-02: it has no code path at all for ContractData or ContractCode entries --
//   Soroban's own per-contract storage and deployed wasm, the same class of gap as the
//   two bugs above, just two more ledger-entry types with zero handling.
// - CAP-0046-12: it never reads LedgerCloseMeta's own evictedKeys at all (a ledger-level
//   field, not even per-transaction), and it has no code path for TtlEntry changes
//   either -- two more unhandled facts from the same state-archival mechanism.
//
// It reads LedgerCloseMeta V1 and V2 and TransactionMeta V3 and V4 -- a protocol-23 ledger
// isn't the bug here, so it must be a DROP and not a whole-ledger miss.
//
// All ten dropped observations (across seven classes of bug) leave the indexer processing
// the ledger fine -- it just reports the wrong fact, which the replay harness should
// catch as a DROP, not a crash.
//
//   node broken-indexer.mjs <corpus-dir>
//
// See docs/replay-protocol.md and docs/indexer-hardening-guide.md sections 3 and 4.

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(path.join(path.dirname(fileURLToPath(import.meta.url)), 'x.js'));
const { xdr, StrKey, SignerKey, scValToNative } = require('@stellar/stellar-sdk');
const corpus = process.argv[2];
if (!corpus) {
  console.error('usage: broken-indexer.mjs <corpus-dir>');
  process.exit(2);
}

function canonicalAsset(trustLineAsset) {
  if (trustLineAsset.type === 'assetTypeNative') return 'native';
  const alphaNum = trustLineAsset.alphaNum4 ?? trustLineAsset.alphaNum12;
  const code = Buffer.from(alphaNum.assetCode.value).toString('ascii').replace(/\0+$/, '');
  const issuer = StrKey.encodeEd25519PublicKey(Buffer.from(alphaNum.issuer.ed25519.value));
  return `${code}:${issuer}`;
}

const emit = (o) => process.stdout.write(JSON.stringify(o) + '\n');
emit({
  indexer:
    'reference-js-broken-cap40-truncation-cap73-envelope-gating-cap67-soroban-only-events-wb677-v0-meta-participants',
  version: '0.1.0',
});

// THE BUG (CAP-0073 / wallet-backend#731): only this one operation type's own code path
// ever looks for a trustline change. A trustline created by any other operation type --
// InvokeHostFunction included -- has no matching branch here and is silently missed.
const OPERATION_TYPE_WITH_TRUSTLINE_HANDLING = 'changeTrust';

// Same transfer-event parsing as the good indexer; the bug is in which events reach it.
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
  return {
    kind: 'asset_transferred',
    from: scValToNative(topics[1]),
    to: scValToNative(topics[2]),
    asset: String(scValToNative(topics[3])),
    amount: amount.toString(),
  };
}

function accountOfEntry(entry) {
  return entry?.data?.type === 'account'
    ? StrKey.encodeEd25519PublicKey(Buffer.from(entry.data.account.accountId.ed25519.value))
    : null;
}

// THE BUG (wallet-backend#677): reads the TransactionMeta union's V0 arm, the only arm
// with a bare `operations` field. Every ledger since meta V1 leaves it unset, so this
// returns early with nothing -- dead code that reads like working code.
function participantsForMeta(txApplyProcessing) {
  if (!txApplyProcessing.operations) return [];
  return txApplyProcessing.operations.flatMap((op) =>
    op.changes.map((c) => accountOfEntry(c.created ?? c.updated ?? c.state)).filter(Boolean),
  );
}

const manifest = JSON.parse(fs.readFileSync(path.join(corpus, 'manifest.json'), 'utf8'));
for (const entry of manifest.entries) {
  const bytes = fs.readFileSync(path.join(corpus, entry.file));
  const observations = [];
  try {
    const lcm = xdr.LedgerCloseMeta.fromXDR(bytes);
    const ledger = lcm.v1 ?? lcm.v2;
    const envelopeOps = ledger.txSet.v1TxSet.phases[0].v0Components[0].txsMaybeDiscountedFee
      .txs[0].v1.tx.operations;
    const envelopeSource = StrKey.encodeEd25519PublicKey(
      Buffer.from(
        ledger.txSet.v1TxSet.phases[0].v0Components[0].txsMaybeDiscountedFee.txs[0].v1.tx
          .sourceAccount.ed25519.value,
      ),
    );
    for (const trm of ledger.txProcessing) {
      const meta = trm.txApplyProcessing.v3 ?? trm.txApplyProcessing.v4;
      if (!meta) continue;
      if (trm.result.result.result.type === 'txSuccess') {
        const participants = new Set([
          envelopeSource,
          ...trm.feeProcessing.map((c) => accountOfEntry(c.created ?? c.updated ?? c.state)).filter(Boolean),
          ...participantsForMeta(trm.txApplyProcessing),
        ]);
        const txHash = Buffer.from(trm.result.transactionHash.value).toString('hex');
        for (const account of participants) {
          observations.push({ kind: 'transaction_participant', transaction_hash: txHash, account_id: account });
        }
      }
      // THE BUG (CAP-0067): events only ever come from a Soroban transaction. A classic
      // Payment's SAC transfer event sits on its V4 operation meta with sorobanMeta
      // absent, so it never reaches the parser below.
      const events = !meta.sorobanMeta
        ? []
        : trm.txApplyProcessing.v4
          ? meta.operations.flatMap((op) => op.events)
          : meta.sorobanMeta.events;
      for (const event of events) {
        const transfer = assetTransferred(event);
        if (transfer) observations.push(transfer);
      }
      for (const [opIndex, opMeta] of meta.operations.entries()) {
        const opType = envelopeOps[opIndex].body.type;
        for (const change of opMeta.changes) {
          const entryData = change.updated ?? change.created;
          if (!entryData) continue;

          if (entryData.data.type === 'account') {
            const account = entryData.data.account;
            const accountId = StrKey.encodeEd25519PublicKey(Buffer.from(account.accountId.ed25519.value));
            for (const signer of account.signers) {
              // THE BUG (CAP-0040 / wallet-backend#716): a signed-payload signer has a
              // 32-byte ed25519 pubkey plus a separate payload. Report only the pubkey,
              // re-encoded as a plain Ed25519 signer -- the payload is silently dropped.
              const signerKey =
                signer.key.type === 'signerKeyTypeEd25519SignedPayload'
                  ? StrKey.encodeEd25519PublicKey(
                      Buffer.from(signer.key.ed25519SignedPayload.ed25519.value),
                    )
                  : SignerKey.encodeSignerKey(signer.key);
              observations.push({
                kind: 'signer_added',
                account_id: accountId,
                signer_key: signerKey,
              });
            }
          } else if (
            entryData.data.type === 'trustline' &&
            change.type === 'ledgerEntryCreated' &&
            opType === OPERATION_TYPE_WITH_TRUSTLINE_HANDLING
          ) {
            const trustLine = entryData.data.trustLine;
            observations.push({
              kind: 'trustline_created',
              account_id: StrKey.encodeEd25519PublicKey(Buffer.from(trustLine.accountId.ed25519.value)),
              asset: canonicalAsset(trustLine.asset),
            });
          }
        }
      }
    }
  } catch {
    // report nothing for a ledger this (broken) indexer can't process at all
  }
  emit({ ledger: entry.id, observations });
}
