# Roadmap

Tracked here so status is visible without reading every issue. Checked items have
a merged PR; see the linked issue for detail.

## Now

- [x] Corpus generator and verifier (`tripwire-corpus`)
- [x] CLI: `generate`, `verify`, `run`
- [x] JS adapter for `@stellar/stellar-sdk`
- [x] CI proves the corpus catches its three source bugs on a pre-fix SDK release
- [x] First tagged release with prebuilt binaries (needed by `stellar-tripwire-action`):
      Linux x86_64, macOS arm64, Windows x86_64
- [ ] Intel macOS (`x86_64-apple-darwin`) binary — dropped from v0.1.0 after its
      runner queued 30+ minutes with every other target done in under 5; revisit
      if this turns out to matter to anyone
- [x] `tripwire run`'s adapter command moved to after `--` (was `--adapter`),
      fixing a real ambiguity discovered via the Java adapter (`java -jar`
      looks like a flag). See CHANGELOG `[Unreleased]`.
- [x] CLI: `replay generate`, `replay verify`, `replay run` (indexer harness,
      separate from the SDK-level `generate`/`verify`/`run` above)

## Next

- [x] Captured entries (real testnet/mainnet ledger history, with provenance):
      one so far — a real CAP-40 signed-payload signer at testnet ledger 4437357,
      the exact ledger wallet-backend#716 names. See ADR 0003.
- [ ] More captured entries: muxed accounts and the pool-issuer-order shape are
      still synthetic only
- [x] Go adapter for `github.com/stellar/go-stellar-sdk` (the actively
      maintained module; `github.com/stellar/go` is deprecated). Catches a
      real historical bug (`v0.7.1`'s `xdr.NewPoolId`, same class as
      js-stellar-sdk#1766), proven the same way as the JS adapter
      (`scripts/prove-detection-go.sh`). Two checks are honestly
      `unsupported` — the SDK's API has no surface to test them; see
      `adapters/go/README.md`.
- [x] Java adapter for `network.lightsail:stellar-sdk` (the actively
      maintained module; GitHub redirects `stellar/java-stellar-sdk` here).
      Found a third, independent instance of the asset-ordering bug class —
      this one currently open, not historical. Filed
      [lightsail-network/java-stellar-sdk#849](https://github.com/lightsail-network/java-stellar-sdk/issues/849)
      with a verified reproduction. `scripts/prove-detection-java.sh` tracks
      it; see `adapters/java/README.md`.
- [x] Python adapter for `stellar-sdk` (py-stellar-base), a genuinely
      independent pure-Python XDR implementation. Finds **no bug** — every
      check with a real equivalent in this SDK passes, including the
      asset-ordering class Go and Java each got wrong in some version;
      `LiquidityPoolAsset`'s own source comments "Compare asset issuers by
      raw key bytes, as stellar-core does," and it does. `pip`/`venv` weren't
      preinstalled in this environment; bootstrapped from Ubuntu's own signed
      `python3-pip` package (checksum-verified, extracted without running
      `dpkg` or any script) rather than an unapproved remote script. See
      `adapters/python/README.md`.
- [ ] Rust SDK (`soroban-sdk` / `stellar-xdr`) adapter — searched crates.io
      properly this time (4 candidates: `stellar-baselib`, `stellar-base`,
      `substrate-stellar-xdr`, `rust-stellar-xdr`, `kuknos-xdr-tmp`). None
      qualify: two depend on the official `stellar-xdr` crate directly, one
      is a near-verbatim republish of its generated code (diffed to confirm),
      and two are abandoned (2019, 2021) and predate Soroban, CAP-40 and even
      liquidity pools. Unlike JS/Go/Java/Python, Rust's Stellar XDR ecosystem
      is close to a single-implementation monopoly — a real finding, not a
      gap in the search.

## Linter

- [x] `missing-depth-cap`: an ESLint rule flagging a function that recurses on
      an `ScVal` or authorization-tree-shaped parameter with no depth/size
      guard. Real tests, including a case the first implementation actually
      missed (recursion via `.flatMap(fn)`, not just `fn(x)` — caught by
      testing, then fixed). See `linter/README.md`.
- [x] `unvalidated-field-as-key`: flags a memo, muxed account, or Soroban
      authorization value used directly as a lookup key (object property,
      `Map`/`Set` method, template literal), with no canonicalization step
      first. Built on the RFP's own named allow-list (memo, Soroban auth
      trees, muxed account IDs), not general taint analysis. See
      `linter/README.md` and `linter/docs/unvalidated-field-as-key.md`.
- [x] `participants-from-envelope`: flags an operation-type dispatch table
      (a `{opType: handlerFn, ...}` object literal) looked up and called
      with no fallback for a type it doesn't cover. Blocked for a while on
      a real reason — an earlier GitHub code search for a TypeScript
      instance to scope the rule against came up empty — until research for
      the per-CAP coverage manifest turned up a real, public, MIT-licensed
      Stellar effects-parsing library whose dispatch table has no
      `invokeHostFunction` key at all (dormant since 2023, predating
      Soroban; not reported as a live bug — see `linter/docs/participants-from-envelope.md`
      for why). Recognizes the risky operation by *name* with no type
      annotation needed, unlike the other two rules, which is what lets it
      flag that real plain-JavaScript example directly — its own test suite
      includes the real excerpt, flagged as-is.
- [ ] Publish `linter/` to npm (currently install-from-source only)

## Later

- [x] Indexer replay harness (`tripwire-replay`, `tripwire replay
      generate|verify|run`): a corpus of whole, structurally valid synthetic
      `LedgerCloseMeta` values (not single decoded values, like the
      SDK-level corpus) that an indexer adapter reads and reports facts
      ("observations") from, compared against the manifest's expectations.
      The first entry wraps the same real captured testnet transaction as
      `captured-testnet-signed-payload-signer`, inside a minimal real
      ledger — verified by test to carry the identical signer. Two reference
      indexers in `replay/reference-js/` prove detection end to end: one
      correct, one reproducing wallet-backend#716's exact bug (dropping a
      signed-payload signer's payload); `scripts/prove-detection-replay.sh`
      asserts both in CI. See `docs/replay-protocol.md`.
- [x] Second replay entry, independent of the captured transaction:
      `cap73-sac-trust-ledger`, a wholly synthetic ledger reproducing
      wallet-backend#731 — a trustline created by a Soroban
      `InvokeHostFunction` call into the Stellar Asset Contract's `trust()`
      (CAP-0073), not a `ChangeTrust` operation. A test asserts the
      operation really is `InvokeHostFunction` (no `ChangeTrust` anywhere)
      while the expected observation is a trustline created, proving the
      entry tests the exact envelope-vs-meta mismatch the sighting
      describes; independently cross-checked with the official `stellar
      xdr decode` CLI. Both reference indexers updated: the correct one
      derives the trustline fact from entry changes alone, the broken one
      now reproduces #731 too (dispatches on envelope operation type,
      so it only ever looks for a trustline change under `ChangeTrust`
      and misses the one from `InvokeHostFunction`) alongside its existing
      CAP-40 bug. `scripts/prove-detection-replay.sh` asserts both of the
      broken indexer's drops, not just one.
- [x] Indexer-hardening guide, publishable on developers.stellar.org (after
      the core/platform-engineer review the RFP itself asks for):
      `docs/indexer-hardening-guide.md`. Every specific claim sourced —
      the RFP's own text, the two real wallet-backend sightings, Stellar's
      developer docs — with secondary (not `stellar-core`-source-verified)
      claims marked inline, exactly the kind the RFP's own review gate
      exists to catch.
- [x] Per-CAP coverage manifest: [`docs/cap-coverage.md`](docs/cap-coverage.md).
      Fetched the real CAP list from `stellar/stellar-protocol` rather than
      working from memory — which caught real surprises, e.g. CAP-0087's
      title ("Host functions for ML-DSA signature verification") suggests a
      new signer type like CAP-0040's, but its actual XDR diff is only a
      `ContractCostType` enum addition; and CAP-0046-06 (the SAC interface
      CAP-0073 extends) turns out to carry no XDR of its own at all. Five
      CAPs are covered (0027, 0038, 0040, 0046-01, 0073); 18 are real,
      read-in-depth, not-yet-covered gaps, several directly touching this
      project's own code (e.g. `evicted_keys` and `SorobanAuthorizationEntry`
      are already fields tripwire-replay sets, always empty, from CAP-0046-12
      and CAP-0046-11 respectively). `scripts/check-cap-coverage.sh` checks
      the "Covered" table's claimed entry IDs against what the generators
      actually produce today, wired into the `rust` CI job.
