#!/usr/bin/env bash
# Proves the replay harness actually catches a dropped observation, not just that it can
# print a report: runs the correct reference indexer and requires an all-PASS result, then
# runs the deliberately broken one -- which reproduces ten dropped observations across
# seven independent bugs: wallet-backend#716 (CAP-0040 signer truncation), wallet-backend#731
# (CAP-0073 trustline missed because effects are gated on envelope operation type), the
# pre-CAP-0067 assumption that only Soroban transactions emit events (a classic Payment's
# transfer event missed), wallet-backend#677 (participants read from the V0 meta arm only,
# so a sponsor changed only in operation meta is never one), CAP-0084 (a transfer to a
# muxed contract address reports the plain address but drops which multiplexed ID it went
# to), CAP-0023 (no code path at all for a claimed claimable balance), CAP-0046-02 (no
# code path at all for ContractData or ContractCode entries, two drops at once), and
# CAP-0046-12 (no code path for evictedKeys or TtlEntry changes, two more drops) -- and
# requires all ten to be caught as DROP. If this fails, the harness has stopped
# detecting them.
set -euo pipefail
cd "$(dirname "$0")/.."

work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
cargo build -q -p stellar-tripwire
bin=target/debug/tripwire
"$bin" replay generate "$work/corpus" >/dev/null
(cd replay/reference-js && npm ci --silent)

good="$("$bin" replay run "$work/corpus" -- node replay/reference-js/good-indexer.mjs)"; echo "$good"
if ! echo "$good" | grep -qE "^[0-9]+ passed, 0 dropped, 0 missing$"; then
  echo "correct indexer was not reported as all-PASS"; exit 1
fi

set +e
broken="$("$bin" replay run "$work/corpus" -- node replay/reference-js/broken-indexer.mjs)"
code=$?
set -e
echo "$broken"
if [ "$code" -eq 0 ]; then echo "broken indexer was not caught (exit 0)"; exit 1; fi
echo "$broken" | grep -q "DROP  captured-signed-payload-signer-ledger" || {
  echo "NOT DETECTED: broken indexer's CAP-0040 truncation (wallet-backend#716)"; exit 1
}
echo "$broken" | grep -q "DROP  cap73-sac-trust-ledger" || {
  echo "NOT DETECTED: broken indexer's CAP-0073 envelope-type gating (wallet-backend#731)"; exit 1
}
echo "$broken" | grep -q "DROP  cap67-classic-payment-transfer-event-ledger" || {
  echo "NOT DETECTED: broken indexer's CAP-0067 Soroban-only event collection"; exit 1
}
# Only the sponsor: the claimant is the envelope source, which #677 still attributes.
echo "$broken" | grep -q "DROP  captured-pubnet-claimed-sponsored-balance-ledger / .*GAYUSR2YAYWIDOXHJ37IKUOX2MLCBT4EVLXOU2G2VDB34TCWKSL3WC6H" || {
  echo "NOT DETECTED: broken indexer's V0-only meta participants (wallet-backend#677)"; exit 1
}
echo "$broken" | grep -q "DROP  cap84-muxed-contract-transfer-event-ledger" || {
  echo "NOT DETECTED: broken indexer's dropped CAP-0084 to_muxed_id"; exit 1
}
echo "$broken" | grep -q "DROP  captured-pubnet-claimed-sponsored-balance-ledger / .*claimable_balance_claimed" || {
  echo "NOT DETECTED: broken indexer's missing CAP-0023 claimable-balance code path"; exit 1
}
echo "$broken" | grep -q "DROP  cap73-sac-trust-ledger / .*contract_data_written" || {
  echo "NOT DETECTED: broken indexer's missing CAP-0046-02 ContractData code path"; exit 1
}
echo "$broken" | grep -q "DROP  cap73-sac-trust-ledger / .*contract_code_deployed" || {
  echo "NOT DETECTED: broken indexer's missing CAP-0046-02 ContractCode code path"; exit 1
}
echo "$broken" | grep -q "DROP  evicted-contract-data-ledger / .*contract_data_evicted" || {
  echo "NOT DETECTED: broken indexer's missing CAP-0046-12 evictedKeys code path"; exit 1
}
echo "$broken" | grep -q "DROP  evicted-contract-data-ledger / .*contract_ttl_extended" || {
  echo "NOT DETECTED: broken indexer's missing CAP-0046-12 TtlEntry code path"; exit 1
}
echo "detection proven: all ten of the broken indexer's dropped observations were caught, the correct one passed clean"
