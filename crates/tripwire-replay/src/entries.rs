//! The generated replay entries.

use anyhow::{Context, Result, bail};
use stellar_xdr::{
    AccountEntry, AccountEntryExt, AccountId, AlphaNum4, Asset, AssetCode4, BytesM,
    ClaimableBalanceId, ContractCodeEntry, ContractCodeEntryExt, ContractDataDurability,
    ContractDataEntry, ContractEvent, ContractEventBody, ContractEventType, ContractEventV0,
    ContractId, ContractIdPreimage, ExtendFootprintTtlOp, ExtendFootprintTtlResult, ExtensionPoint,
    GeneralizedTransactionSet, Hash, HashIdPreimage, HashIdPreimageContractId, HostFunction,
    Int128Parts, InvokeContractArgs, InvokeHostFunctionOp, InvokeHostFunctionResult,
    LedgerCloseMeta, LedgerCloseMetaExt, LedgerCloseMetaV1, LedgerCloseMetaV2, LedgerEntry,
    LedgerEntryChange, LedgerEntryChanges, LedgerEntryData, LedgerEntryExt, LedgerHeader,
    LedgerHeaderExt, LedgerHeaderHistoryEntry, LedgerHeaderHistoryEntryExt, LedgerKey,
    LedgerKeyContractData, Limits, Memo, MuxedAccount, MuxedContract, Operation, OperationBody,
    OperationMeta, OperationMetaV2, OperationResult, OperationResultTr, PaymentOp, PaymentResult,
    Preconditions, PublicKey, ReadXdr, ScAddress, ScMap, ScMapEntry, ScString, ScSymbol, ScVal,
    SequenceNumber, SetOptionsResult, Signer, StellarValue, StellarValueExt, String32, StringM,
    Thresholds, TimePoint, Transaction, TransactionEnvelope, TransactionEvent,
    TransactionEventStage, TransactionExt, TransactionMeta, TransactionMetaV3, TransactionMetaV4,
    TransactionPhase, TransactionResult, TransactionResultExt, TransactionResultMeta,
    TransactionResultMetaV1, TransactionResultPair, TransactionResultResult, TransactionSetV1,
    TransactionSignaturePayload, TransactionSignaturePayloadTaggedTransaction,
    TransactionV1Envelope, TrustLineAsset, TrustLineEntry, TrustLineEntryExt, TtlEntry,
    TxSetComponent, TxSetComponentTxsMaybeDiscountedFee, Uint256, VecM, WriteXdr,
};

use crate::manifest::{Observation, ReplayEntry, Source, SourceKind};
use crate::sha256_hex;

const WALLET_BACKEND: &str = "https://github.com/stellar/wallet-backend/issues";

fn zero_hash() -> Hash {
    Hash([0u8; 32])
}

/// A minimal, structurally valid ledger header. Linkage fields (previous-ledger hash,
/// bucket-list hash, tx-set result hash) are zeroed: this isn't a historical-chain-valid
/// ledger, only a structurally valid one an indexer's decoder will accept.
fn minimal_ledger_header(
    ledger_seq: u32,
    ledger_version: u32,
    tx_set_hash: Hash,
) -> Result<LedgerHeader> {
    Ok(LedgerHeader {
        ledger_version,
        previous_ledger_hash: zero_hash(),
        scp_value: StellarValue {
            tx_set_hash,
            close_time: TimePoint(0),
            upgrades: VecM::default(),
            ext: StellarValueExt::Basic,
        },
        tx_set_result_hash: zero_hash(),
        bucket_list_hash: zero_hash(),
        ledger_seq,
        total_coins: 0,
        fee_pool: 0,
        inflation_seq: 0,
        id_pool: 0,
        base_fee: 100,
        base_reserve: 5_000_000,
        max_tx_set_size: 1000,
        skip_list: [zero_hash(), zero_hash(), zero_hash(), zero_hash()],
        ext: LedgerHeaderExt::V0,
    })
}

/// A one-phase generalized transaction set holding only `tx`.
fn single_tx_set(tx: &TransactionEnvelope) -> Result<GeneralizedTransactionSet> {
    Ok(GeneralizedTransactionSet::V1(TransactionSetV1 {
        previous_ledger_hash: zero_hash(),
        phases: VecM::try_from(vec![TransactionPhase::V0(VecM::try_from(vec![
            TxSetComponent::TxsetCompTxsMaybeDiscountedFee(TxSetComponentTxsMaybeDiscountedFee {
                base_fee: None,
                txs: VecM::try_from(vec![tx.clone()])?,
            }),
        ])?)])?,
    }))
}

/// A successful single-operation result. `transaction_hash` is zeroed: it's not a real
/// transaction hash and nothing here checks it (see docs/wallet-backend-validation.md for
/// a consumer that does).
fn single_op_success(op_result: OperationResultTr) -> Result<TransactionResultPair> {
    Ok(TransactionResultPair {
        transaction_hash: zero_hash(),
        result: TransactionResult {
            fee_charged: 100,
            result: TransactionResultResult::TxSuccess(VecM::try_from(vec![
                OperationResult::OpInner(op_result),
            ])?),
            ext: TransactionResultExt::V0,
        },
    })
}

fn header_entry(ledger_seq: u32) -> Result<LedgerHeaderHistoryEntry> {
    header_entry_at_version(ledger_seq, 26)
}

fn header_entry_at_version(
    ledger_seq: u32,
    ledger_version: u32,
) -> Result<LedgerHeaderHistoryEntry> {
    let header = minimal_ledger_header(ledger_seq, ledger_version, zero_hash())?;
    let header_hash = Hash(sha256_32(&header.to_xdr(Limits::none())?));
    Ok(LedgerHeaderHistoryEntry {
        hash: header_hash,
        header,
        ext: LedgerHeaderHistoryEntryExt::V0,
    })
}

/// Wraps `tx` as the sole transaction in a minimal, structurally valid synthetic ledger,
/// with `entry_changes` as the single operation's recorded ledger-entry changes (what a
/// correctly-implemented `stellar-core` would have produced).
fn minimal_ledger(
    ledger_seq: u32,
    tx: &TransactionEnvelope,
    entry_changes: Vec<LedgerEntryChange>,
    op_result: OperationResultTr,
) -> Result<LedgerCloseMeta> {
    minimal_ledger_with_evictions(ledger_seq, tx, entry_changes, op_result, vec![])
}

/// As `minimal_ledger`, but with a non-empty `evicted_keys` -- CAP-0046-12's state
/// archival, a field every other entry in this project leaves at its zero value.
fn minimal_ledger_with_evictions(
    ledger_seq: u32,
    tx: &TransactionEnvelope,
    entry_changes: Vec<LedgerEntryChange>,
    op_result: OperationResultTr,
    evicted_keys: Vec<LedgerKey>,
) -> Result<LedgerCloseMeta> {
    let op_meta = OperationMeta {
        changes: LedgerEntryChanges(VecM::try_from(entry_changes)?),
    };
    let tx_meta = TransactionMeta::V3(TransactionMetaV3 {
        ext: ExtensionPoint::V0,
        tx_changes_before: LedgerEntryChanges(VecM::default()),
        operations: VecM::try_from(vec![op_meta])?,
        tx_changes_after: LedgerEntryChanges(VecM::default()),
        soroban_meta: None,
    });

    let tx_processing = vec![TransactionResultMeta {
        result: single_op_success(op_result)?,
        fee_processing: LedgerEntryChanges(VecM::default()),
        tx_apply_processing: tx_meta,
    }];

    Ok(LedgerCloseMeta::V1(LedgerCloseMetaV1 {
        ext: LedgerCloseMetaExt::V0,
        ledger_header: header_entry(ledger_seq)?,
        tx_set: single_tx_set(tx)?,
        tx_processing: VecM::try_from(tx_processing)?,
        upgrades_processing: VecM::default(),
        scp_info: VecM::default(),
        total_byte_size_of_live_soroban_state: 0,
        evicted_keys: VecM::try_from(evicted_keys)?,
        unused: VecM::default(),
    }))
}

fn sha256_32(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// The real captured CAP-40 signed-payload-signer transaction
/// (`captured-testnet-signed-payload-signer` in `tripwire-corpus`), wrapped in a minimal
/// synthetic ledger, with the ledger-entry change a correct `stellar-core` would have
/// produced: the signer added to the source account.
fn captured_signed_payload_signer_ledger() -> Result<(ReplayEntry, Vec<u8>)> {
    let generated = tripwire_corpus::generate_entries().context("generating base corpus")?;
    let (base_entry, raw_tx) = generated
        .into_iter()
        .find(|(e, _)| e.id == "captured-testnet-signed-payload-signer")
        .context("captured-testnet-signed-payload-signer missing from tripwire-corpus")?;

    let strkey = base_entry
        .checks
        .iter()
        .find_map(|c| match c {
            tripwire_corpus::Check::SignedPayloadStrkey { strkey } => Some(strkey.clone()),
            _ => None,
        })
        .context("base entry has no SignedPayloadStrkey check")?;

    let tx = TransactionEnvelope::from_xdr(&raw_tx, Limits::none())
        .context("decoding the base entry's transaction")?;
    let source_account_id = match &tx {
        TransactionEnvelope::Tx(v1) => match &v1.tx.source_account {
            MuxedAccount::Ed25519(k) => AccountId(PublicKey::PublicKeyTypeEd25519(k.clone())),
            MuxedAccount::MuxedEd25519(m) => {
                AccountId(PublicKey::PublicKeyTypeEd25519(m.ed25519.clone()))
            }
        },
        _ => bail!("expected a v1 transaction envelope"),
    };
    let signer_key = match &tx {
        TransactionEnvelope::Tx(v1) => match &v1.tx.operations[0].body {
            OperationBody::SetOptions(op) => op
                .signer
                .clone()
                .map(|s| s.key)
                .context("base entry's transaction has no SetOptions signer")?,
            _ => bail!("expected a SetOptions operation"),
        },
        _ => bail!("expected a v1 transaction envelope"),
    };

    // What a correct stellar-core would have changed: the account entry gains this signer.
    // The "before" account state is a minimal, otherwise-empty account -- this harness
    // only checks that the *signer* fact is reported, not the rest of the account.
    let before_account = AccountEntry {
        account_id: source_account_id.clone(),
        balance: 100_000_000,
        seq_num: SequenceNumber(1),
        num_sub_entries: 0,
        inflation_dest: None,
        flags: 0,
        home_domain: String32::default(),
        thresholds: Thresholds([1, 0, 0, 0]),
        signers: VecM::default(),
        ext: AccountEntryExt::V0,
    };
    let mut after_account = before_account.clone();
    after_account.signers = VecM::try_from(vec![Signer {
        key: signer_key.clone(),
        weight: 1,
    }])?;

    let changes = vec![
        LedgerEntryChange::State(LedgerEntry {
            last_modified_ledger_seq: 1,
            data: LedgerEntryData::Account(before_account),
            ext: LedgerEntryExt::V0,
        }),
        LedgerEntryChange::Updated(LedgerEntry {
            last_modified_ledger_seq: 2,
            data: LedgerEntryData::Account(after_account),
            ext: LedgerEntryExt::V0,
        }),
    ];

    let ledger = minimal_ledger(
        2,
        &tx,
        changes,
        OperationResultTr::SetOptions(SetOptionsResult::Success),
    )?;
    let bytes = ledger.to_xdr(Limits::none())?;

    let entry = ReplayEntry {
        id: "captured-signed-payload-signer-ledger".to_string(),
        title: "A real CAP-40 signed-payload signer, added, inside a minimal ledger".to_string(),
        cap: Some("CAP-0040".to_string()),
        file: "entries/captured-signed-payload-signer-ledger.xdr".to_string(),
        sha256: sha256_hex(&bytes),
        source: Source {
            kind: SourceKind::RealTxSyntheticLedger,
            detail:
                "The transaction is real, captured from Stellar testnet (see tripwire-corpus's \
                 captured-testnet-signed-payload-signer entry for provenance). The surrounding \
                 ledger -- header, hashes, close time, the account's prior state -- is synthetic: \
                 structurally valid, not chain-valid. ledger_seq is a placeholder (2), not the \
                 real testnet ledger number."
                    .to_string(),
        },
        sightings: vec![
            format!("{WALLET_BACKEND}/716"),
            format!("{WALLET_BACKEND}/729"),
        ],
        observations: vec![Observation::SignerAdded {
            account_id: encode_account_id(&source_account_id)?,
            signer_key: strkey,
        }],
    };

    Ok((entry, bytes))
}

/// A 32-byte key whose first byte is `first` and the rest a fixed fill -- not a valid
/// curve point on purpose. See `tripwire-corpus`'s identical helper for why that's fine.
fn synthetic_key(first: u8, fill: u8) -> Uint256 {
    let mut b = [fill; 32];
    b[0] = first;
    Uint256(b)
}

fn synthetic_account_id(k: Uint256) -> AccountId {
    AccountId(PublicKey::PublicKeyTypeEd25519(k))
}

/// A wholly synthetic ledger: a Soroban `InvokeHostFunction` call into a contract's
/// `trust` entry point (the Stellar Asset Contract's `trust()`, introduced by CAP-0073)
/// creates a trustline for the calling account -- the ledger-entry change a correct
/// `stellar-core` produces, with no `ChangeTrust` operation anywhere in the transaction.
/// An indexer that only looks for trustline changes under a `ChangeTrust` operation type
/// misses this one entirely; see wallet-backend#731.
fn cap73_sac_trust_ledger() -> Result<(ReplayEntry, Vec<u8>)> {
    let holder_key = synthetic_key(0x11, 0x11);
    let holder = synthetic_account_id(holder_key.clone());
    let issuer = synthetic_account_id(synthetic_key(0x22, 0x22));
    let contract = ContractId(Hash([0x33; 32]));

    let asset = TrustLineAsset::CreditAlphanum4(AlphaNum4 {
        asset_code: AssetCode4(*b"USD\0"),
        issuer: issuer.clone(),
    });

    let op = Operation {
        source_account: None,
        body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
            host_function: HostFunction::InvokeContract(InvokeContractArgs {
                contract_address: ScAddress::Contract(contract.clone()),
                function_name: ScSymbol("trust".parse()?),
                args: VecM::default(),
            }),
            auth: VecM::default(),
        }),
    };

    let tx = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx: Transaction {
            source_account: MuxedAccount::Ed25519(holder_key),
            fee: 100,
            seq_num: SequenceNumber(1),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: VecM::try_from(vec![op])?,
            ext: TransactionExt::V0,
        },
        signatures: VecM::default(),
    });

    let trustline = TrustLineEntry {
        account_id: holder.clone(),
        asset,
        balance: 0,
        limit: i64::MAX,
        flags: 1, // AUTHORIZED_FLAG -- the SAC authorizes what it creates
        ext: TrustLineEntryExt::V0,
    };

    // CAP-0046-02: the same invocation also touches the contract's own ledger entries --
    // a storage write under a named key, and the deployed wasm itself. Neither is
    // required to make a trust() call succeed; they're here because nothing in this
    // project decoded either entry type before this.
    let contract_data = ContractDataEntry {
        ext: ExtensionPoint::V0,
        contract: ScAddress::Contract(contract.clone()),
        key: ScVal::Symbol(ScSymbol("owner".parse()?)),
        durability: ContractDataDurability::Persistent,
        val: ScVal::Address(ScAddress::Account(holder.clone())),
    };
    let wasm_hash = Hash([0x44; 32]);
    let contract_code = ContractCodeEntry {
        ext: ContractCodeEntryExt::V0,
        hash: wasm_hash.clone(),
        code: BytesM::try_from(vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00])?, // wasm magic + version
    };

    let changes = vec![
        LedgerEntryChange::Created(LedgerEntry {
            last_modified_ledger_seq: 3,
            data: LedgerEntryData::Trustline(trustline),
            ext: LedgerEntryExt::V0,
        }),
        LedgerEntryChange::Created(LedgerEntry {
            last_modified_ledger_seq: 3,
            data: LedgerEntryData::ContractData(contract_data),
            ext: LedgerEntryExt::V0,
        }),
        LedgerEntryChange::State(LedgerEntry {
            last_modified_ledger_seq: 1,
            data: LedgerEntryData::ContractCode(contract_code),
            ext: LedgerEntryExt::V0,
        }),
    ];

    let ledger = minimal_ledger(
        3,
        &tx,
        changes,
        OperationResultTr::InvokeHostFunction(InvokeHostFunctionResult::Success(zero_hash())),
    )?;
    let bytes = ledger.to_xdr(Limits::none())?;

    let entry = ReplayEntry {
        id: "cap73-sac-trust-ledger".to_string(),
        title: "A trustline created by a Soroban InvokeHostFunction call (CAP-0073 SAC \
                trust()), not a ChangeTrust operation"
            .to_string(),
        cap: Some("CAP-0073".to_string()),
        file: "entries/cap73-sac-trust-ledger.xdr".to_string(),
        sha256: sha256_hex(&bytes),
        source: Source {
            kind: SourceKind::Synthetic,
            detail: "Everything here is constructed: a minimal InvokeHostFunction operation \
                     calling a contract's trust function, and the trustline ledger-entry \
                     change a correct stellar-core would have produced from it. The contract \
                     address and the issuer/holder accounts are placeholders -- this \
                     reproduces wallet-backend#731's shape structurally, not byte for byte. \
                     Also carries this project's only coverage of CAP-0046-02: a \
                     ContractDataEntry write (a Persistent, Symbol-keyed storage slot) and a \
                     ContractCodeEntry (the deployed wasm, magic bytes only) for the same \
                     contract, neither required for trust() to succeed but both real \
                     ledger-entry types this invocation's meta would carry on a live network."
                .to_string(),
        },
        sightings: vec![format!("{WALLET_BACKEND}/731")],
        observations: vec![
            Observation::TrustlineCreated {
                account_id: encode_account_id(&holder)?,
                asset: format!("USD:{}", encode_account_id(&issuer)?),
            },
            Observation::ContractDataWritten {
                contract: encode_contract_id(&contract),
                key: "owner".to_string(),
                durability: "persistent".to_string(),
            },
            Observation::ContractCodeDeployed {
                hash: hex::encode(wasm_hash.0),
            },
        ],
    };

    Ok((entry, bytes))
}

/// The network the synthetic ledgers' SAC addresses are derived for. Nothing else in a
/// replay ledger depends on the network.
pub const NETWORK_PASSPHRASE: &str = "Test SDF Network ; September 2015";

/// The Stellar Asset Contract address of `asset`. CAP-0067 publishes classic asset events
/// under this address whether or not the contract has been deployed.
pub fn sac_contract_id(asset: &Asset) -> Result<ContractId> {
    let preimage = HashIdPreimage::ContractId(HashIdPreimageContractId {
        network_id: Hash(sha256_32(NETWORK_PASSPHRASE.as_bytes())),
        contract_id_preimage: ContractIdPreimage::Asset(asset.clone()),
    });
    Ok(ContractId(Hash(sha256_32(
        &preimage.to_xdr(Limits::none())?,
    ))))
}

fn i128_val(n: i64) -> ScVal {
    ScVal::I128(Int128Parts {
        hi: if n < 0 { -1 } else { 0 },
        lo: n as u64,
    })
}

fn contract_event(contract: ContractId, topics: Vec<ScVal>, data: ScVal) -> Result<ContractEvent> {
    Ok(ContractEvent {
        ext: ExtensionPoint::V0,
        contract_id: Some(contract),
        type_: ContractEventType::Contract,
        body: ContractEventBody::V0(ContractEventV0 {
            topics: VecM::try_from(topics)?,
            data,
        }),
    })
}

/// The protocol 23+ shape: `LedgerCloseMetaV2` (CAP-0063) carrying `TransactionMetaV4`
/// (CAP-0067), with `op_meta` as the single operation's changes and events and
/// `tx_events` as the transaction-level events.
fn minimal_ledger_v2(
    ledger_seq: u32,
    tx: &TransactionEnvelope,
    op_meta: OperationMetaV2,
    tx_events: Vec<TransactionEvent>,
    op_result: OperationResultTr,
) -> Result<LedgerCloseMeta> {
    let tx_meta = TransactionMeta::V4(TransactionMetaV4 {
        ext: ExtensionPoint::V0,
        tx_changes_before: LedgerEntryChanges(VecM::default()),
        operations: VecM::try_from(vec![op_meta])?,
        tx_changes_after: LedgerEntryChanges(VecM::default()),
        soroban_meta: None,
        events: VecM::try_from(tx_events)?,
        diagnostic_events: VecM::default(),
    });
    let tx_processing = vec![TransactionResultMetaV1 {
        ext: ExtensionPoint::V0,
        result: single_op_success(op_result)?,
        fee_processing: LedgerEntryChanges(VecM::default()),
        tx_apply_processing: tx_meta,
        post_tx_apply_fee_processing: LedgerEntryChanges(VecM::default()),
    }];
    Ok(LedgerCloseMeta::V2(LedgerCloseMetaV2 {
        ext: LedgerCloseMetaExt::V0,
        ledger_header: header_entry(ledger_seq)?,
        tx_set: single_tx_set(tx)?,
        tx_processing: VecM::try_from(tx_processing)?,
        upgrades_processing: VecM::default(),
        scp_info: VecM::default(),
        total_byte_size_of_live_soroban_state: 0,
        evicted_keys: VecM::default(),
    }))
}

fn trustline_entry(
    account: &AccountId,
    asset: &TrustLineAsset,
    balance: i64,
    seq: u32,
) -> LedgerEntry {
    LedgerEntry {
        last_modified_ledger_seq: seq,
        data: LedgerEntryData::Trustline(TrustLineEntry {
            account_id: account.clone(),
            asset: asset.clone(),
            balance,
            limit: i64::MAX,
            flags: 1, // AUTHORIZED_FLAG
            ext: TrustLineEntryExt::V0,
        }),
        ext: LedgerEntryExt::V0,
    }
}

/// A wholly synthetic protocol 23+ ledger: a classic `Payment` of 2.5 USD between two
/// accounts, neither of them the issuer. Its operation meta carries the CAP-0067 `transfer`
/// event published under the USD Stellar Asset Contract's address. The transaction has no
/// Soroban operation and no `sorobanMeta`, which is what CAP-0067's own rationale says
/// `TransactionMetaV3` assumed every event-carrying transaction would have.
fn cap67_classic_payment_transfer_event_ledger() -> Result<(ReplayEntry, Vec<u8>)> {
    const LEDGER: u32 = 4;
    const AMOUNT: i64 = 25_000_000;
    let sender_key = synthetic_key(0x44, 0x44);
    let sender = synthetic_account_id(sender_key.clone());
    let receiver_key = synthetic_key(0x55, 0x55);
    let receiver = synthetic_account_id(receiver_key.clone());
    let issuer = synthetic_account_id(synthetic_key(0x66, 0x66));
    let usd = AlphaNum4 {
        asset_code: AssetCode4(*b"USD\0"),
        issuer: issuer.clone(),
    };
    let asset_str = format!("USD:{}", encode_account_id(&issuer)?);

    let op = Operation {
        source_account: None,
        body: OperationBody::Payment(PaymentOp {
            destination: MuxedAccount::Ed25519(receiver_key),
            asset: Asset::CreditAlphanum4(usd.clone()),
            amount: AMOUNT,
        }),
    };
    let tx = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx: Transaction {
            source_account: MuxedAccount::Ed25519(sender_key),
            fee: 100,
            seq_num: SequenceNumber(1),
            cond: Preconditions::None,
            memo: Memo::None, // with a memo, CAP-0067 turns `data` into a map; kept plain here
            operations: VecM::try_from(vec![op])?,
            ext: TransactionExt::V0,
        },
        signatures: VecM::default(),
    });

    let tl_asset = TrustLineAsset::CreditAlphanum4(usd.clone());
    let changes = vec![
        LedgerEntryChange::State(trustline_entry(&sender, &tl_asset, 100_000_000, 1)),
        LedgerEntryChange::Updated(trustline_entry(
            &sender,
            &tl_asset,
            100_000_000 - AMOUNT,
            LEDGER,
        )),
        LedgerEntryChange::State(trustline_entry(&receiver, &tl_asset, 0, 1)),
        LedgerEntryChange::Updated(trustline_entry(&receiver, &tl_asset, AMOUNT, LEDGER)),
    ];
    let transfer = contract_event(
        sac_contract_id(&Asset::CreditAlphanum4(usd))?,
        vec![
            ScVal::Symbol(ScSymbol("transfer".parse()?)),
            ScVal::Address(ScAddress::Account(sender.clone())),
            ScVal::Address(ScAddress::Account(receiver.clone())),
            ScVal::String(ScString(StringM::try_from(asset_str.as_str())?)),
        ],
        i128_val(AMOUNT),
    )?;
    // CAP-0067: "Initial fee charged is always emitted with TRANSACTION_EVENT_STAGE_BEFORE_ALL_TXS".
    let fee = TransactionEvent {
        stage: TransactionEventStage::BeforeAllTxs,
        event: contract_event(
            sac_contract_id(&Asset::Native)?,
            vec![
                ScVal::Symbol(ScSymbol("fee".parse()?)),
                ScVal::Address(ScAddress::Account(sender.clone())),
            ],
            i128_val(100),
        )?,
    };

    let ledger = minimal_ledger_v2(
        LEDGER,
        &tx,
        OperationMetaV2 {
            ext: ExtensionPoint::V0,
            changes: LedgerEntryChanges(VecM::try_from(changes)?),
            events: VecM::try_from(vec![transfer])?,
        },
        vec![fee],
        OperationResultTr::Payment(PaymentResult::Success),
    )?;
    let bytes = ledger.to_xdr(Limits::none())?;

    let entry = ReplayEntry {
        id: "cap67-classic-payment-transfer-event-ledger".to_string(),
        title: "A classic Payment whose transfer is reported as a CAP-0067 contract event, \
                in a transaction with no Soroban meta"
            .to_string(),
        cap: Some("CAP-0067".to_string()),
        file: "entries/cap67-classic-payment-transfer-event-ledger.xdr".to_string(),
        sha256: sha256_hex(&bytes),
        source: Source {
            kind: SourceKind::Synthetic,
            detail: format!(
                "Everything here is constructed, in the protocol 23+ meta shape: \
                 LedgerCloseMetaV2 (CAP-0063) with TransactionMetaV4 (CAP-0067). One classic \
                 Payment of {AMOUNT} stroops of USD, neither party the issuer and no memo, so \
                 the event data is a plain i128. The transfer event's contract is the USD \
                 Stellar Asset Contract address derived for \"{NETWORK_PASSPHRASE}\", and the \
                 fee event's is the native one. fee_processing is left empty even though the \
                 fee event is present, the same simplification as the other replay entries. \
                 No public sighting: CAP-0067's own design rationale states the assumption \
                 this tests (\"TransactionMetaV3 assumed events would only be emitted for \
                 Soroban\")."
            ),
        },
        sightings: vec![],
        observations: vec![Observation::AssetTransferred {
            from: encode_account_id(&sender)?,
            to: encode_account_id(&receiver)?,
            asset: asset_str,
            amount: AMOUNT.to_string(),
            to_muxed_id: None,
        }],
    };

    Ok((entry, bytes))
}

fn encode_contract_id(id: &ContractId) -> String {
    let ContractId(Hash(bytes)) = id;
    stellar_strkey::Contract(*bytes).to_string().to_string()
}

/// A wholly synthetic protocol 23+ ledger: a Soroban call into the USD Stellar Asset
/// Contract's `transfer()`, with the destination passed as `ScAddress::MuxedContract`
/// (CAP-0084). Per CAP-0084's own Events section, the resulting `transfer` event's
/// `topics` carry only the plain, unmuxed contract address -- the multiplexing ID moves
/// into `data` as `to_muxed_id` (`SCV_U64`), the same demultiplexing CAP-0027 already
/// requires classic events to do for a muxed G-account destination. An indexer that reads
/// `to_muxed_id` already for CAP-0027 but never checks for it on a contract-address
/// destination misses this one.
fn cap84_muxed_contract_transfer_event_ledger() -> Result<(ReplayEntry, Vec<u8>)> {
    const LEDGER: u32 = 5;
    const AMOUNT: i64 = 7_500_000;
    const MUXED_ID: u64 = 42;

    let sender_key = synthetic_key(0x77, 0x77);
    let sender = synthetic_account_id(sender_key.clone());
    let issuer = synthetic_account_id(synthetic_key(0x88, 0x88));
    let usd = AlphaNum4 {
        asset_code: AssetCode4(*b"USD\0"),
        issuer: issuer.clone(),
    };
    let asset = Asset::CreditAlphanum4(usd);
    let asset_str = format!("USD:{}", encode_account_id(&issuer)?);
    let sac = sac_contract_id(&asset)?;
    let dest_contract = ContractId(Hash(synthetic_key(0x99, 0x99).0));
    let dest_contract_strkey = encode_contract_id(&dest_contract);
    let dest_plain = ScAddress::Contract(dest_contract.clone());
    let dest_muxed = ScAddress::MuxedContract(MuxedContract {
        id: MUXED_ID,
        contract_id: dest_contract,
    });

    let op = Operation {
        source_account: None,
        body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
            host_function: HostFunction::InvokeContract(InvokeContractArgs {
                contract_address: ScAddress::Contract(sac.clone()),
                function_name: ScSymbol("transfer".parse()?),
                args: VecM::try_from(vec![
                    ScVal::Address(ScAddress::Account(sender.clone())),
                    ScVal::Address(dest_muxed),
                    i128_val(AMOUNT),
                ])?,
            }),
            auth: VecM::default(),
        }),
    };
    let tx = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx: Transaction {
            source_account: MuxedAccount::Ed25519(sender_key),
            fee: 100,
            seq_num: SequenceNumber(1),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: VecM::try_from(vec![op])?,
            ext: TransactionExt::V0,
        },
        signatures: VecM::default(),
    });

    let data = ScVal::Map(Some(ScMap(VecM::try_from(vec![
        ScMapEntry {
            key: ScVal::Symbol(ScSymbol("amount".parse()?)),
            val: i128_val(AMOUNT),
        },
        ScMapEntry {
            key: ScVal::Symbol(ScSymbol("to_muxed_id".parse()?)),
            val: ScVal::U64(MUXED_ID),
        },
    ])?)));
    let transfer = contract_event(
        sac,
        vec![
            ScVal::Symbol(ScSymbol("transfer".parse()?)),
            ScVal::Address(ScAddress::Account(sender.clone())),
            ScVal::Address(dest_plain),
            ScVal::String(ScString(StringM::try_from(asset_str.as_str())?)),
        ],
        data,
    )?;

    let ledger = minimal_ledger_v2(
        LEDGER,
        &tx,
        OperationMetaV2 {
            ext: ExtensionPoint::V0,
            changes: LedgerEntryChanges(VecM::default()),
            events: VecM::try_from(vec![transfer])?,
        },
        vec![],
        OperationResultTr::InvokeHostFunction(InvokeHostFunctionResult::Success(zero_hash())),
    )?;
    let bytes = ledger.to_xdr(Limits::none())?;

    let entry = ReplayEntry {
        id: "cap84-muxed-contract-transfer-event-ledger".to_string(),
        title: "A SAC transfer to a muxed contract address: topics carry the plain contract \
                address, data carries to_muxed_id"
            .to_string(),
        cap: Some("CAP-0084".to_string()),
        file: "entries/cap84-muxed-contract-transfer-event-ledger.xdr".to_string(),
        sha256: sha256_hex(&bytes),
        source: Source {
            kind: SourceKind::Synthetic,
            detail: "Everything here is constructed: a Soroban InvokeHostFunction call into \
                     the USD Stellar Asset Contract's transfer(), with the destination passed \
                     as ScAddress::MuxedContract { id: 42, .. }. Per CAP-0084's own \
                     Specification and Events sections (read directly, not assumed from the \
                     title): the resulting transfer event's topics carry only the plain, \
                     unmuxed contract address, and the multiplexing ID moves into data as \
                     to_muxed_id (SCV_U64) instead -- introducing no new event format, per the \
                     CAP's own text, just reusing CAP-0067's data-map convention. No public \
                     sighting: added because this project's own per-CAP audit flagged it."
                .to_string(),
        },
        sightings: vec![],
        observations: vec![Observation::AssetTransferred {
            from: encode_account_id(&sender)?,
            to: dest_contract_strkey,
            asset: asset_str,
            amount: AMOUNT.to_string(),
            to_muxed_id: Some(MUXED_ID.to_string()),
        }],
    };

    Ok((entry, bytes))
}

/// Mainnet. Only the captured pubnet entry uses it, to recompute its transaction's hash.
const PUBNET_PASSPHRASE: &str = "Public Global Stellar Network ; September 2015";

/// A real pubnet transaction, sliced verbatim out of pubnet ledger 59280000 (see
/// `captured_pubnet_claimed_sponsored_balance_ledger` for provenance): its envelope, and
/// its whole `TransactionResultMetaV1` (result pair, fee processing, V4 meta).
static PUBNET_SPONSOR_TX_ENVELOPE: &[u8] =
    include_bytes!("../captured/pubnet-59280000-74484df6-envelope.xdr");
static PUBNET_SPONSOR_TX_RESULT_META: &[u8] =
    include_bytes!("../captured/pubnet-59280000-74484df6-result-meta.xdr");

/// The network hash of a v1 transaction envelope: sha256 of its signature payload.
pub fn transaction_hash(tx: &TransactionEnvelope, passphrase: &str) -> Result<Hash> {
    let TransactionEnvelope::Tx(v1) = tx else {
        bail!("expected a v1 transaction envelope");
    };
    let payload = TransactionSignaturePayload {
        network_id: Hash(sha256_32(passphrase.as_bytes())),
        tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(v1.tx.clone()),
    };
    Ok(Hash(sha256_32(&payload.to_xdr(Limits::none())?)))
}

/// Every account whose account entry any operation's meta touches, in first-seen order.
fn accounts_changed_by_operations(operations: &[OperationMetaV2]) -> Result<Vec<String>> {
    let mut accounts = Vec::new();
    for op in operations {
        for change in op.changes.0.iter() {
            let account = match change {
                LedgerEntryChange::Created(e)
                | LedgerEntryChange::Updated(e)
                | LedgerEntryChange::State(e)
                | LedgerEntryChange::Restored(e) => match &e.data {
                    LedgerEntryData::Account(a) => Some(&a.account_id),
                    _ => None,
                },
                LedgerEntryChange::Removed(LedgerKey::Account(k)) => Some(&k.account_id),
                LedgerEntryChange::Removed(_) => None,
            };
            if let Some(id) = account {
                let strkey = encode_account_id(id)?;
                if !accounts.contains(&strkey) {
                    accounts.push(strkey);
                }
            }
        }
    }
    Ok(accounts)
}

/// `CODE:ISSUER` for a credit asset, `"native"` for XLM. Mirrors the JS reference
/// indexer's `canonicalAsset`.
fn canonical_asset_str(asset: &Asset) -> Result<String> {
    Ok(match asset {
        Asset::Native => "native".to_string(),
        Asset::CreditAlphanum4(a) => format!(
            "{}:{}",
            String::from_utf8_lossy(&a.asset_code.0).trim_end_matches('\0'),
            encode_account_id(&a.issuer)?
        ),
        Asset::CreditAlphanum12(a) => format!(
            "{}:{}",
            String::from_utf8_lossy(&a.asset_code.0).trim_end_matches('\0'),
            encode_account_id(&a.issuer)?
        ),
    })
}

/// Every `ClaimableBalanceEntry` any operation's meta removes (a `ClaimClaimableBalanceOp`,
/// CAP-0023), matched against that same operation's own `State`/`Updated`/`Created` change
/// for the entry -- which carries the asset and amount the bare `Removed` key doesn't.
fn claimed_balances(operations: &[OperationMetaV2]) -> Result<Vec<Observation>> {
    let mut out = Vec::new();
    for op in operations {
        for change in op.changes.0.iter() {
            let LedgerEntryChange::Removed(LedgerKey::ClaimableBalance(removed)) = change else {
                continue;
            };
            let ClaimableBalanceId::ClaimableBalanceIdTypeV0(Hash(removed_id)) =
                &removed.balance_id;
            let entry = op.changes.0.iter().find_map(|c| {
                let data = match c {
                    LedgerEntryChange::Created(e)
                    | LedgerEntryChange::Updated(e)
                    | LedgerEntryChange::State(e)
                    | LedgerEntryChange::Restored(e) => Some(&e.data),
                    LedgerEntryChange::Removed(_) => None,
                }?;
                match data {
                    LedgerEntryData::ClaimableBalance(cb) => {
                        let ClaimableBalanceId::ClaimableBalanceIdTypeV0(Hash(id)) = &cb.balance_id;
                        (id == removed_id).then_some(cb)
                    }
                    _ => None,
                }
            });
            let Some(cb) = entry else {
                bail!(
                    "a ClaimableBalanceEntry was removed with no matching State/Updated/Created change in the same operation"
                );
            };
            out.push(Observation::ClaimableBalanceClaimed {
                balance_id: hex::encode(removed_id),
                asset: canonical_asset_str(&cb.asset)?,
                amount: cb.amount.to_string(),
            });
        }
    }
    Ok(out)
}

/// A real pubnet transaction in which an operation changes an account the envelope never
/// names. The claimant adds a trustline and claims a claimable balance that a third
/// account sponsored. Claiming it releases the sponsor's reserve, so the operation meta
/// updates the sponsor's account entry (`numSponsoring` 14 to 12). The envelope and the
/// whole per-transaction meta are real; only the ledger around them is synthetic.
fn captured_pubnet_claimed_sponsored_balance_ledger() -> Result<(ReplayEntry, Vec<u8>)> {
    const LEDGER: u32 = 59_280_000;
    const LEDGER_VERSION: u32 = 23; // the real ledger's protocol version
    let tx = TransactionEnvelope::from_xdr(PUBNET_SPONSOR_TX_ENVELOPE, Limits::none())
        .context("decoding the captured pubnet envelope")?;
    let result_meta =
        TransactionResultMetaV1::from_xdr(PUBNET_SPONSOR_TX_RESULT_META, Limits::none())
            .context("decoding the captured pubnet result meta")?;

    // The two captured files belong together: the envelope's pubnet hash is the hash the
    // result pair records.
    let hash = transaction_hash(&tx, PUBNET_PASSPHRASE)?;
    if hash != result_meta.result.transaction_hash {
        bail!("captured envelope and result meta are from different transactions");
    }
    if !matches!(
        result_meta.result.result.result,
        TransactionResultResult::TxSuccess(_)
    ) {
        bail!("the captured transaction should have succeeded");
    }
    let TransactionMeta::V4(meta) = &result_meta.tx_apply_processing else {
        bail!("expected the captured transaction's meta to be V4");
    };
    let participants = accounts_changed_by_operations(&meta.operations)?;
    let claims = claimed_balances(&meta.operations)?;
    let transaction_hash = hex::encode(hash.0);

    let ledger = LedgerCloseMeta::V2(LedgerCloseMetaV2 {
        ext: LedgerCloseMetaExt::V0,
        ledger_header: header_entry_at_version(LEDGER, LEDGER_VERSION)?,
        tx_set: single_tx_set(&tx)?,
        tx_processing: VecM::try_from(vec![result_meta.clone()])?,
        upgrades_processing: VecM::default(),
        scp_info: VecM::default(),
        total_byte_size_of_live_soroban_state: 0,
        evicted_keys: VecM::default(),
    });
    let bytes = ledger.to_xdr(Limits::none())?;

    let entry = ReplayEntry {
        id: "captured-pubnet-claimed-sponsored-balance-ledger".to_string(),
        title: "A real pubnet claim of a sponsored claimable balance, where the sponsor is \
                changed by the operation but named nowhere in the envelope"
            .to_string(),
        cap: Some("CAP-0033".to_string()),
        file: "entries/captured-pubnet-claimed-sponsored-balance-ledger.xdr".to_string(),
        sha256: sha256_hex(&bytes),
        source: Source {
            kind: SourceKind::RealTxSyntheticLedger,
            detail: format!(
                "The transaction is real: pubnet ledger {LEDGER} (protocol {LEDGER_VERSION}, \
                 closed 2025-10-08T00:12:58Z), transaction {transaction_hash}, index 12 of 317 \
                 in tx_processing. Read on 2026-12-14 from the AWS public blockchain data \
                 lake, https://aws-public-blockchain.s3.us-east-2.amazonaws.com/v1.1/stellar/\
                 ledgers/pubnet/FC77B3FF--59264000-59327999/FC77757F--59280000.xdr.zst \
                 (zstd LedgerCloseMetaBatch, sha256 \
                 9b0b469f30562f24a29273e112d6a20590ef45cc675229f28cf8794446e5f912). Two \
                 pieces were re-encoded from it unchanged: the envelope (the tx-set member \
                 whose pubnet hash matches) and its whole TransactionResultMetaV1 (result \
                 pair, fee_processing, TransactionMetaV4, post_tx_apply_fee_processing). The \
                 generator recomputes the hash from the envelope and requires it to match the \
                 result pair. The ledger around them is synthetic: header (real ledger_seq \
                 and protocol version, zeroed hashes and close time) and a one-transaction \
                 tx set. Found in a published sweep of pubnet ledgers on wallet-backend#677. \
                 The same operation is also this project's only coverage of CAP-0023's \
                 ClaimClaimableBalanceOp: its meta carries the full ClaimableBalanceEntry \
                 (claimants, predicates, asset, amount) in a State change immediately before \
                 the Removed key for the same balance ID."
            ),
        },
        sightings: vec![format!("{WALLET_BACKEND}/677")],
        observations: participants
            .into_iter()
            .map(|account_id| Observation::TransactionParticipant {
                transaction_hash: transaction_hash.clone(),
                account_id,
            })
            .chain(claims)
            .collect(),
    };

    Ok((entry, bytes))
}

fn encode_account_id(id: &AccountId) -> Result<String> {
    let PublicKey::PublicKeyTypeEd25519(Uint256(bytes)) = &id.0;
    Ok(stellar_strkey::ed25519::PublicKey(*bytes)
        .to_string()
        .to_string())
}

/// A wholly synthetic ledger exercising `LedgerCloseMetaV1.evicted_keys`
/// (CAP-0046-12 state archival), a field every other entry in this project leaves at
/// its zero value: an unrelated contract's `ContractDataEntry` key is named evicted,
/// while the transaction's own `ExtendFootprintTTLOp` extends a different, still-live
/// entry's `TtlEntry.live_until_ledger_seq`. Two distinct CAP-0046-12 facts (one entry
/// expiring away, one being kept alive), deliberately not entangled with each other.
fn evicted_contract_data_ledger() -> Result<(ReplayEntry, Vec<u8>)> {
    const LEDGER: u32 = 6;
    const LIVE_UNTIL: u32 = 600_000;

    let holder_key = synthetic_key(0xAA, 0xAA);
    let evicted_contract = ContractId(Hash(synthetic_key(0xCC, 0xCC).0));
    let evicted_key = LedgerKey::ContractData(LedgerKeyContractData {
        contract: ScAddress::Contract(evicted_contract.clone()),
        key: ScVal::Symbol(ScSymbol("cache".parse()?)),
        durability: ContractDataDurability::Temporary,
    });

    let op = Operation {
        source_account: None,
        body: OperationBody::ExtendFootprintTtl(ExtendFootprintTtlOp {
            ext: ExtensionPoint::V0,
            extend_to: 500_000,
        }),
    };
    let tx = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx: Transaction {
            source_account: MuxedAccount::Ed25519(holder_key),
            fee: 100,
            seq_num: SequenceNumber(1),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: VecM::try_from(vec![op])?,
            ext: TransactionExt::V0,
        },
        signatures: VecM::default(),
    });

    let key_hash = Hash(synthetic_key(0xDD, 0xDD).0);
    let changes = vec![
        LedgerEntryChange::State(LedgerEntry {
            last_modified_ledger_seq: 1,
            data: LedgerEntryData::Ttl(TtlEntry {
                key_hash: key_hash.clone(),
                live_until_ledger_seq: 100_000,
            }),
            ext: LedgerEntryExt::V0,
        }),
        LedgerEntryChange::Updated(LedgerEntry {
            last_modified_ledger_seq: LEDGER,
            data: LedgerEntryData::Ttl(TtlEntry {
                key_hash: key_hash.clone(),
                live_until_ledger_seq: LIVE_UNTIL,
            }),
            ext: LedgerEntryExt::V0,
        }),
    ];

    let ledger = minimal_ledger_with_evictions(
        LEDGER,
        &tx,
        changes,
        OperationResultTr::ExtendFootprintTtl(ExtendFootprintTtlResult::Success),
        vec![evicted_key],
    )?;
    let bytes = ledger.to_xdr(Limits::none())?;

    let entry = ReplayEntry {
        id: "evicted-contract-data-ledger".to_string(),
        title: "A ContractDataEntry evicted in evicted_keys, alongside an \
                ExtendFootprintTTLOp keeping a different entry alive"
            .to_string(),
        cap: Some("CAP-0046-12".to_string()),
        file: "entries/evicted-contract-data-ledger.xdr".to_string(),
        sha256: sha256_hex(&bytes),
        source: Source {
            kind: SourceKind::Synthetic,
            detail: "Everything here is constructed. LedgerCloseMetaV1.evicted_keys names \
                     one ContractData key (a Temporary-durability \"cache\" slot on an \
                     unrelated contract) as evicted this ledger close -- this field is a \
                     VecM every other entry in this project leaves empty. Separately, the \
                     transaction's own ExtendFootprintTTLOp changes a different, still-live \
                     entry's TtlEntry.live_until_ledger_seq from 100,000 to 600,000. The two \
                     facts are deliberately unrelated: eviction and extension are opposite \
                     outcomes for CAP-0046-12's TTL mechanism, not two views of one entry."
                .to_string(),
        },
        sightings: vec![],
        observations: vec![
            Observation::ContractDataEvicted {
                contract: encode_contract_id(&evicted_contract),
                key: "cache".to_string(),
            },
            Observation::ContractTtlExtended {
                key_hash: hex::encode(key_hash.0),
                live_until_ledger_seq: LIVE_UNTIL.to_string(),
            },
        ],
    };

    Ok((entry, bytes))
}

pub fn generate_replay_entries() -> Result<Vec<(ReplayEntry, Vec<u8>)>> {
    Ok(vec![
        captured_signed_payload_signer_ledger()?,
        cap73_sac_trust_ledger()?,
        cap67_classic_payment_transfer_event_ledger()?,
        captured_pubnet_claimed_sponsored_balance_ledger()?,
        cap84_muxed_contract_transfer_event_ledger()?,
        evicted_contract_data_ledger()?,
    ])
}
