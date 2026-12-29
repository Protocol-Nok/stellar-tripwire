use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub schema: u32,
    pub xdr_crate: String,
    pub entries: Vec<ReplayEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReplayEntry {
    pub id: String,
    pub title: String,
    pub cap: Option<String>,
    /// Path of the raw `LedgerCloseMeta` XDR file, relative to the corpus root.
    pub file: String,
    pub sha256: String,
    pub source: Source,
    pub sightings: Vec<String>,
    /// Facts an indexer that extracts this ledger correctly must report. See
    /// `docs/replay-protocol.md` in the main repo for exactly how.
    pub observations: Vec<Observation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Source {
    pub kind: SourceKind,
    /// What's real and what's synthetic about this ledger, stated explicitly -- never
    /// just "captured" or "synthetic" alone, since a replay entry can wrap a real
    /// transaction inside an otherwise-synthetic ledger.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// The transaction is real (captured from a real ledger); the surrounding ledger
    /// (header, hashes, close time) is synthetic.
    RealTxSyntheticLedger,
    /// Everything, including the transaction, is constructed.
    Synthetic,
}

/// A fact a correct indexer must report having seen. Closed set, like `tripwire-corpus`'s
/// `Check`: an indexer either implements a kind or reports it unsupported, and a kind it
/// never mentions counts as dropped, not passed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Observation {
    /// A signer was added to `account_id`, with signer key `signer_key` (a strkey,
    /// possibly a long `P...` CAP-40 key -- the point of this observation kind).
    SignerAdded {
        account_id: String,
        signer_key: String,
    },
    /// A trustline for `asset` (canonical `CODE:ISSUER`, or `"native"`) was created for
    /// `account_id`. The point: this can happen via a Soroban `InvokeHostFunction` call
    /// into the Stellar Asset Contract's `trust()` (CAP-0073), not only via a classic
    /// `ChangeTrust` operation -- an indexer that only looks for the latter misses it.
    TrustlineCreated { account_id: String, asset: String },
    /// `amount` (a decimal integer string, in stroops) of `asset` (canonical `CODE:ISSUER`,
    /// or `"native"`) moved from `from` to `to`. Since CAP-0067 a classic operation reports
    /// this as a SAC-shaped `transfer` contract event in its operation meta. An indexer
    /// that only reads events from Soroban transactions misses it.
    AssetTransferred {
        from: String,
        to: String,
        asset: String,
        amount: String,
        /// Present only when the destination is a muxed contract address (CAP-0084): the
        /// `to` above is the plain, unmuxed contract address found in `topics` (CAP-0084
        /// keeps multiplexing out of topics), and this is the multiplexing ID (a decimal
        /// `u64`) CAP-0084 moves into `data` as `to_muxed_id` instead -- the same
        /// demultiplexing CAP-0027 already requires for a muxed G-account destination.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_muxed_id: Option<String>,
    },
    /// `account_id` is a participant in the transaction `transaction_hash` (lowercase hex):
    /// its account entry changed in the meta of one of that successful transaction's
    /// operations. The point: an account can be changed by an operation without being
    /// named anywhere in the envelope -- a sponsor whose reserve is released when a
    /// sponsored claimable balance is claimed (CAP-0033) is the case seen on pubnet -- so
    /// only the meta says it took part.
    TransactionParticipant {
        transaction_hash: String,
        account_id: String,
    },
    /// A `ClaimableBalanceEntry` with ID `balance_id` (lowercase hex of the `Hash` inside
    /// `ClaimableBalanceIdTypeV0`) carrying `amount` (a decimal integer string, in
    /// stroops) of `asset` (canonical `CODE:ISSUER`, or `"native"`) was claimed: removed
    /// from the ledger by a `ClaimClaimableBalanceOp` (CAP-0023). The point: the entry's
    /// own `State` change (its full claimants and predicates) appears in the same
    /// operation's meta right before its `Removed` key -- an indexer that only watches
    /// for the `Removed` key loses the amount and asset the balance held.
    ClaimableBalanceClaimed {
        balance_id: String,
        asset: String,
        amount: String,
    },
}
