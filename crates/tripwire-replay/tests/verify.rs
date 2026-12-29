use std::fs;

use tripwire_replay::{generate_replay_entries, verify_dir, write_replay_corpus};

#[test]
fn generation_is_deterministic() {
    let a = generate_replay_entries().unwrap();
    let b = generate_replay_entries().unwrap();
    assert_eq!(a, b);
    assert!(!a.is_empty());
}

#[test]
fn a_fresh_corpus_verifies_including_regen() {
    let dir = tempfile::tempdir().unwrap();
    write_replay_corpus(dir.path()).unwrap();
    let findings = verify_dir(dir.path(), true).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn every_entry_says_why_it_exists_and_what_to_expect() {
    for (e, _) in generate_replay_entries().unwrap() {
        assert!(
            !e.sightings.is_empty() || e.cap.is_some(),
            "{} has no reason",
            e.id
        );
        assert!(!e.observations.is_empty(), "{} has no observations", e.id);
    }
}

#[test]
fn a_flipped_byte_is_caught() {
    let dir = tempfile::tempdir().unwrap();
    let m = write_replay_corpus(dir.path()).unwrap();
    let path = dir.path().join(&m.entries[0].file);
    let mut bytes = fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 0x01;
    fs::write(&path, bytes).unwrap();
    let findings = verify_dir(dir.path(), false).unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f.message.contains("sha256") || f.message.contains("decode")),
        "{findings:?}"
    );
}

#[test]
fn the_real_captured_transaction_is_actually_embedded() {
    // Not just "some bytes decode" -- the entry really does wrap the exact transaction
    // tripwire-corpus's captured-testnet-signed-payload-signer entry carries.
    use stellar_xdr::{LedgerCloseMeta, Limits, OperationBody, ReadXdr, TransactionEnvelope};

    let (entry, bytes) = generate_replay_entries()
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let ledger = LedgerCloseMeta::from_xdr(&bytes, Limits::none()).unwrap();
    let LedgerCloseMeta::V1(v1) = ledger else {
        panic!("expected V1")
    };
    let stellar_xdr::GeneralizedTransactionSet::V1(set) = v1.tx_set;
    let stellar_xdr::TransactionPhase::V0(components) = &set.phases[0] else {
        panic!("expected a V0 phase")
    };
    let stellar_xdr::TxSetComponent::TxsetCompTxsMaybeDiscountedFee(c) = &components[0];
    let TransactionEnvelope::Tx(tx) = &c.txs[0] else {
        panic!("expected a v1 envelope")
    };
    let OperationBody::SetOptions(op) = &tx.tx.operations[0].body else {
        panic!("expected a SetOptions operation")
    };
    op.signer.as_ref().expect("a signer");
    let encoded = tripwire_corpus::generate_entries()
        .unwrap()
        .into_iter()
        .find(|(e, _)| e.id == "captured-testnet-signed-payload-signer")
        .unwrap()
        .0;
    let expected_strkey = encoded
        .checks
        .iter()
        .find_map(|c| match c {
            tripwire_corpus::Check::SignedPayloadStrkey { strkey } => Some(strkey.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(entry.observations.len(), 1);
    match &entry.observations[0] {
        tripwire_replay::Observation::SignerAdded { signer_key, .. } => {
            assert_eq!(*signer_key, expected_strkey);
        }
        other => panic!("expected a SignerAdded observation, got {other:?}"),
    }
}

#[test]
fn the_cap73_entry_reports_a_trustline_created_by_invoke_host_function() {
    // Not just "some ledger decodes" -- the entry's one operation really is
    // InvokeHostFunction (no ChangeTrust anywhere), yet the expected observation is a
    // trustline created, proving the harness tests exactly the envelope-vs-meta mismatch
    // wallet-backend#731 describes.
    use stellar_xdr::{
        LedgerCloseMeta, LedgerEntryChange, LedgerEntryData, Limits, OperationBody, ReadXdr,
        TransactionEnvelope, TransactionMeta,
    };

    let (entry, bytes) = generate_replay_entries()
        .unwrap()
        .into_iter()
        .find(|(e, _)| e.id == "cap73-sac-trust-ledger")
        .unwrap();
    let ledger = LedgerCloseMeta::from_xdr(&bytes, Limits::none()).unwrap();
    let LedgerCloseMeta::V1(v1) = ledger else {
        panic!("expected V1")
    };
    let stellar_xdr::GeneralizedTransactionSet::V1(set) = &v1.tx_set;
    let stellar_xdr::TransactionPhase::V0(components) = &set.phases[0] else {
        panic!("expected a V0 phase")
    };
    let stellar_xdr::TxSetComponent::TxsetCompTxsMaybeDiscountedFee(c) = &components[0];
    let TransactionEnvelope::Tx(tx) = &c.txs[0] else {
        panic!("expected a v1 envelope")
    };
    assert!(
        matches!(
            tx.tx.operations[0].body,
            OperationBody::InvokeHostFunction(_)
        ),
        "expected an InvokeHostFunction operation"
    );

    // CAP-0046-02: the same operation's meta also carries a ContractDataEntry and a
    // ContractCodeEntry, two ledger-entry types no other entry in this project exercises.
    let TransactionMeta::V3(meta) = &v1.tx_processing[0].tx_apply_processing else {
        panic!("expected TransactionMetaV3")
    };
    let changes = &meta.operations[0].changes;
    assert!(
        changes.0.iter().any(|c| matches!(
            c,
            LedgerEntryChange::Created(e) if matches!(e.data, LedgerEntryData::ContractData(_))
        )),
        "expected a Created ContractData change"
    );
    assert!(
        changes.0.iter().any(|c| matches!(
            c,
            LedgerEntryChange::State(e) if matches!(e.data, LedgerEntryData::ContractCode(_))
        )),
        "expected a State ContractCode change"
    );

    assert_eq!(entry.observations.len(), 3);
    match &entry.observations[0] {
        tripwire_replay::Observation::TrustlineCreated { asset, .. } => {
            assert!(asset.starts_with("USD:G"), "unexpected asset: {asset}");
        }
        other => panic!("expected a TrustlineCreated observation, got {other:?}"),
    }
    match &entry.observations[1] {
        tripwire_replay::Observation::ContractDataWritten {
            key, durability, ..
        } => {
            assert_eq!(key, "owner");
            assert_eq!(durability, "persistent");
        }
        other => panic!("expected a ContractDataWritten observation, got {other:?}"),
    }
    match &entry.observations[2] {
        tripwire_replay::Observation::ContractCodeDeployed { hash } => {
            assert_eq!(hash.len(), 64, "expected lowercase hex of a 32-byte hash");
        }
        other => panic!("expected a ContractCodeDeployed observation, got {other:?}"),
    }
}

#[test]
fn the_cap67_entry_carries_its_transfer_only_as_a_classic_operation_event() {
    // The operation is a classic Payment, the transaction has no Soroban meta, and the
    // transfer appears only as a CAP-0067 event under the asset's SAC address, which is
    // recomputed here rather than reusing the generator's own derivation.
    use stellar_xdr::{
        AlphaNum4, Asset, AssetCode4, ContractEventBody, ContractId, ContractIdPreimage, Hash,
        HashIdPreimage, HashIdPreimageContractId, LedgerCloseMeta, Limits, OperationBody, ReadXdr,
        ScAddress, ScVal, TransactionEnvelope, TransactionMeta, WriteXdr,
    };

    let (entry, bytes) = generate_replay_entries()
        .unwrap()
        .into_iter()
        .find(|(e, _)| e.id == "cap67-classic-payment-transfer-event-ledger")
        .unwrap();
    let LedgerCloseMeta::V2(v2) = LedgerCloseMeta::from_xdr(&bytes, Limits::none()).unwrap() else {
        panic!("expected LedgerCloseMeta V2, the protocol 23+ shape")
    };
    let stellar_xdr::GeneralizedTransactionSet::V1(set) = &v2.tx_set;
    let stellar_xdr::TransactionPhase::V0(components) = &set.phases[0] else {
        panic!("expected a V0 phase")
    };
    let stellar_xdr::TxSetComponent::TxsetCompTxsMaybeDiscountedFee(c) = &components[0];
    let TransactionEnvelope::Tx(tx) = &c.txs[0] else {
        panic!("expected a v1 envelope")
    };
    let OperationBody::Payment(payment) = &tx.tx.operations[0].body else {
        panic!("expected a classic Payment operation")
    };

    let TransactionMeta::V4(meta) = &v2.tx_processing[0].tx_apply_processing else {
        panic!("expected TransactionMeta V4")
    };
    assert!(
        meta.soroban_meta.is_none(),
        "a classic transaction has no Soroban meta"
    );
    let event = &meta.operations[0].events[0];

    let Asset::CreditAlphanum4(AlphaNum4 { asset_code, issuer }) = &payment.asset else {
        panic!("expected a 4-character credit asset")
    };
    assert_eq!(*asset_code, AssetCode4(*b"USD\0"));
    let preimage = HashIdPreimage::ContractId(HashIdPreimageContractId {
        network_id: Hash(sha2_256(b"Test SDF Network ; September 2015")),
        contract_id_preimage: ContractIdPreimage::Asset(payment.asset.clone()),
    });
    let sac = ContractId(Hash(sha2_256(&preimage.to_xdr(Limits::none()).unwrap())));
    assert_eq!(event.contract_id.as_ref(), Some(&sac));

    let ContractEventBody::V0(body) = &event.body;
    assert_eq!(body.topics.len(), 4);
    assert!(matches!(&body.topics[0], ScVal::Symbol(s) if s.to_string() == "transfer"));
    let ScVal::Address(ScAddress::Account(to)) = &body.topics[2] else {
        panic!("expected the destination account as topic 2")
    };
    let ScVal::I128(amount) = &body.data else {
        panic!("expected a plain i128 amount (no memo, no muxed destination)")
    };
    assert_eq!((amount.hi, amount.lo), (0, payment.amount as u64));

    assert_eq!(entry.observations.len(), 1);
    match &entry.observations[0] {
        tripwire_replay::Observation::AssetTransferred {
            to: obs_to,
            asset,
            amount: obs_amount,
            ..
        } => {
            assert_eq!(*obs_amount, payment.amount.to_string());
            assert_eq!(*obs_to, account_strkey(to));
            assert_eq!(*asset, format!("USD:{}", account_strkey(issuer)));
        }
        other => panic!("expected an AssetTransferred observation, got {other:?}"),
    }
}

fn sha2_256(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
}

fn account_strkey(id: &stellar_xdr::AccountId) -> String {
    let stellar_xdr::PublicKey::PublicKeyTypeEd25519(stellar_xdr::Uint256(k)) = &id.0;
    stellar_strkey::ed25519::PublicKey(*k)
        .to_string()
        .to_string()
}

#[test]
fn the_pubnet_entry_embeds_the_real_transaction_and_its_sponsor_is_only_in_the_meta() {
    use stellar_xdr::{
        AccountEntryExt, AccountEntryExtensionV1Ext, GeneralizedTransactionSet, Hash,
        LedgerCloseMeta, LedgerEntryChange, LedgerEntryData, Limits, ReadXdr, TransactionEnvelope,
        TransactionMeta, TransactionPhase, TransactionSignaturePayload,
        TransactionSignaturePayloadTaggedTransaction, TxSetComponent, WriteXdr,
    };
    // The transaction and sponsor named on wallet-backend#677, typed in from there rather
    // than read back from the generator.
    const TX_HASH: &str = "74484df641d3e35247756d30eb833a30af9bfd516f1ce8394bb593b084cd6410";
    const CLAIMANT: &str = "GBRPHZ3YHXW5ADK3PHEC2SJMC4NDTLX6MA2O2I3KYDPCEXGKRAPLWGGR";
    const SPONSOR: &str = "GAYUSR2YAYWIDOXHJ37IKUOX2MLCBT4EVLXOU2G2VDB34TCWKSL3WC6H";
    // The claimed balance (CAP-0023), typed in from the same captured transaction.
    const BALANCE_ID: &str = "0caa7871a23962f7852adb52fbd2c0c9ff7432809dc4d133c996e8d0bf24fe4d";
    const BALANCE_ASSET: &str = "XBASE:GBWG5LMO26UXYD5YLDYLFBRT5O2TD5453YEPPOG4QKG3PO57OPK6WFCA";
    const BALANCE_AMOUNT: &str = "25000000000";

    let (entry, bytes) = generate_replay_entries()
        .unwrap()
        .into_iter()
        .find(|(e, _)| e.id == "captured-pubnet-claimed-sponsored-balance-ledger")
        .unwrap();
    assert_eq!(
        entry.sightings,
        ["https://github.com/stellar/wallet-backend/issues/677"]
    );
    assert_eq!(
        entry.source.kind,
        tripwire_replay::SourceKind::RealTxSyntheticLedger
    );

    let LedgerCloseMeta::V2(ledger) = LedgerCloseMeta::from_xdr(&bytes, Limits::none()).unwrap()
    else {
        panic!("expected LedgerCloseMetaV2")
    };
    assert_eq!(ledger.ledger_header.header.ledger_seq, 59_280_000);
    assert_eq!(ledger.ledger_header.header.ledger_version, 23);

    // Both captured files are embedded byte for byte.
    let captured =
        |name: &str| fs::read(format!("{}/captured/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let GeneralizedTransactionSet::V1(set) = &ledger.tx_set;
    let TransactionPhase::V0(components) = &set.phases[0] else {
        panic!("expected a V0 phase")
    };
    let TxSetComponent::TxsetCompTxsMaybeDiscountedFee(c) = &components[0];
    let envelope = &c.txs[0];
    let envelope_bytes = envelope.to_xdr(Limits::none()).unwrap();
    assert_eq!(
        envelope_bytes,
        captured("pubnet-59280000-74484df6-envelope.xdr")
    );
    let trm = &ledger.tx_processing[0];
    assert_eq!(
        trm.to_xdr(Limits::none()).unwrap(),
        captured("pubnet-59280000-74484df6-result-meta.xdr")
    );

    // The envelope's pubnet hash is the hash #677 names, and the one the result records.
    let TransactionEnvelope::Tx(v1) = envelope else {
        panic!("expected a v1 envelope")
    };
    let payload = TransactionSignaturePayload {
        network_id: Hash(sha2_256(b"Public Global Stellar Network ; September 2015")),
        tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(v1.tx.clone()),
    };
    let hash = sha2_256(&payload.to_xdr(Limits::none()).unwrap());
    assert_eq!(hex::encode(hash), TX_HASH);
    assert_eq!(trm.result.transaction_hash.0, hash);

    // The sponsor's reserve is released in the claim's operation meta: numSponsoring 14 -> 12.
    let TransactionMeta::V4(meta) = &trm.tx_apply_processing else {
        panic!("expected TransactionMetaV4")
    };
    let num_sponsoring: Vec<u32> = meta.operations[1]
        .changes
        .0
        .iter()
        .filter_map(|change| match change {
            LedgerEntryChange::State(e) | LedgerEntryChange::Updated(e) => match &e.data {
                LedgerEntryData::Account(a) if account_strkey(&a.account_id) == SPONSOR => {
                    match &a.ext {
                        AccountEntryExt::V1(v1) => match &v1.ext {
                            AccountEntryExtensionV1Ext::V2(v2) => Some(v2.num_sponsoring),
                            _ => None,
                        },
                        _ => None,
                    }
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(num_sponsoring, [14, 12]);

    // ... and the sponsor is named nowhere in the envelope.
    let sponsor_key = stellar_strkey::ed25519::PublicKey::from_string(SPONSOR)
        .unwrap()
        .0;
    assert!(!envelope_bytes.windows(32).any(|w| w == sponsor_key));

    let mut expected: Vec<_> = [CLAIMANT, SPONSOR]
        .iter()
        .map(|a| tripwire_replay::Observation::TransactionParticipant {
            transaction_hash: TX_HASH.to_string(),
            account_id: a.to_string(),
        })
        .collect();
    expected.push(tripwire_replay::Observation::ClaimableBalanceClaimed {
        balance_id: BALANCE_ID.to_string(),
        asset: BALANCE_ASSET.to_string(),
        amount: BALANCE_AMOUNT.to_string(),
    });
    assert_eq!(entry.observations, expected);
}

#[test]
fn the_evicted_keys_entry_names_an_evicted_contract_data_key_and_extends_a_different_ttl() {
    // The one entry with a non-empty evicted_keys, and the one entry with an
    // ExtendFootprintTTLOp -- two unrelated CAP-0046-12 facts, not two views of one entry.
    use stellar_xdr::{LedgerCloseMeta, LedgerEntryData, Limits, OperationBody, ReadXdr};

    let (entry, bytes) = generate_replay_entries()
        .unwrap()
        .into_iter()
        .find(|(e, _)| e.id == "evicted-contract-data-ledger")
        .unwrap();
    let LedgerCloseMeta::V1(v1) = LedgerCloseMeta::from_xdr(&bytes, Limits::none()).unwrap() else {
        panic!("expected V1")
    };
    assert_eq!(v1.evicted_keys.len(), 1);
    assert!(
        matches!(&v1.evicted_keys[0], stellar_xdr::LedgerKey::ContractData(_)),
        "expected the evicted key to be ContractData"
    );

    let stellar_xdr::GeneralizedTransactionSet::V1(set) = &v1.tx_set;
    let stellar_xdr::TransactionPhase::V0(components) = &set.phases[0] else {
        panic!("expected a V0 phase")
    };
    let stellar_xdr::TxSetComponent::TxsetCompTxsMaybeDiscountedFee(c) = &components[0];
    let stellar_xdr::TransactionEnvelope::Tx(tx) = &c.txs[0] else {
        panic!("expected a v1 envelope")
    };
    assert!(
        matches!(
            tx.tx.operations[0].body,
            OperationBody::ExtendFootprintTtl(_)
        ),
        "expected an ExtendFootprintTTLOp"
    );

    let stellar_xdr::TransactionMeta::V3(meta) = &v1.tx_processing[0].tx_apply_processing else {
        panic!("expected TransactionMetaV3")
    };
    let ttl_changes: Vec<_> = meta.operations[0]
        .changes
        .0
        .iter()
        .filter(|c| {
            matches!(
                c,
                stellar_xdr::LedgerEntryChange::State(e) | stellar_xdr::LedgerEntryChange::Updated(e)
                    if matches!(e.data, LedgerEntryData::Ttl(_))
            )
        })
        .collect();
    assert_eq!(
        ttl_changes.len(),
        2,
        "expected a before and after TtlEntry change"
    );

    assert_eq!(entry.observations.len(), 2);
    match &entry.observations[0] {
        tripwire_replay::Observation::ContractDataEvicted { key, .. } => {
            assert_eq!(key, "cache");
        }
        other => panic!("expected a ContractDataEvicted observation, got {other:?}"),
    }
    match &entry.observations[1] {
        tripwire_replay::Observation::ContractTtlExtended {
            live_until_ledger_seq,
            ..
        } => {
            assert_eq!(live_until_ledger_seq, "600000");
        }
        other => panic!("expected a ContractTtlExtended observation, got {other:?}"),
    }
}
