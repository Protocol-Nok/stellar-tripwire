# participants-from-envelope

Flags a handler selected by looking up an operation's envelope `type` in a
dispatch table (an object literal keyed by operation-type strings), then
called with no fallback for a type the table doesn't cover.

## Why this matters

This is the [SCF RFP](https://stellar.gitbook.io/scf-handbook/scf-awards/scf-build/rfp-track)'s
third named mistake: deriving participants or effects from the transaction's
*envelope* (which operation the submitter claims ran) instead of the ledger
*meta* (what `stellar-core` actually changed). The concrete instance this
project has in hand is [wallet-backend#731](https://github.com/stellar/wallet-backend/issues/731):
effects were generated only under a `ChangeTrust` operation's own code path,
so when CAP-0073 let a Soroban `InvokeHostFunction` call into the Stellar
Asset Contract's `trust()` create a real trustline, nothing dispatched on
that operation type looked for it — the change was there in the meta,
visible, and silently never reported.

A dispatch table keyed by operation type encodes exactly this assumption:
"every operation type that can produce the ledger-entry change I care about
is a key in this object." A CAP can make that assumption false without
anyone touching the table at all — `tripwire`'s own replay harness
([`cap73-sac-trust-ledger`](https://github.com/Protocol-Nok/stellar-tripwire))
proves this for the trustline case specifically.

## A real instance, not a hypothetical

Earlier attempts to scope this rule stalled for a real reason: a general,
low-false-positive AST pattern for "this specific semantic mistake" is hard
to write, and guessing one without a real example to check it against risks
publishing a rule nobody's code matches. Research for the
[per-CAP coverage manifest](https://github.com/Protocol-Nok/stellar-tripwire/blob/main/docs/cap-coverage.md)
turned one up: [`hawthorne-abendsen/tx-meta-effects-parser`](https://github.com/hawthorne-abendsen/tx-meta-effects-parser)
(MIT licensed, by the stellar.expert team), `src/tx-effects-analyzer.js`,
commit `845a65c`. Its `analyzeOperationEffects` function does exactly this:

```js
function analyzeOperationEffects({operation, meta, result}) {
    const processEffects = effectProcessorMap[operation.type]
    const changes = parseLedgerEntryChanges(meta)
    operation.effects = processEffects({operation, changes, result})
    // ...
}

const effectProcessorMap = {
    createAccount: processCreateAccountEffects,
    payment: processPaymentEffects,
    changeTrust: processChangeTrustEffects,
    // ... (27 more keys, one per classic operation type)
}
```

There is no `invokeHostFunction` key anywhere in that table, and no mention
of "soroban" anywhere in the repository as of that commit — it predates
CAP-0073 and, as far as this check went, Soroban support generally. This
isn't reported as a live bug: the repository's last push was in 2023, its
`package.json` marks it `"private": true`, and it may no longer be the code
path stellar.expert actually runs in production today, none of which this
project verified or could verify from the outside. It's used here only as
the real, public, unmodified basis for this rule's pattern — see the test
suite's own copy of the relevant excerpt, flagged by this rule exactly as
written, not simplified to fit.

## Examples

❌ Incorrect — a type the table doesn't cover produces no effect at all,
silently:

```js
const effectProcessorMap = { changeTrust: onChangeTrust, payment: onPayment };

function analyzeOperationEffects(operation, meta) {
  const processEffects = effectProcessorMap[operation.type];
  return processEffects(operation, meta);
}
```

✅ Correct — derives the fact from the ledger entry changes directly, with no
operation-type gate in the way at all:

```js
function trustlineCreated(changes) {
  return changes.find((c) => c.type === 'trustline' && c.action === 'created');
}
```

✅ Also accepted — an explicit fallback handler at the lookup site, rather
than an absent one:

```js
const effectProcessorMap = { changeTrust: onChangeTrust };

function analyzeOperationEffects(operation, meta) {
  const processEffects = effectProcessorMap[operation.type] ?? genericFromMeta;
  return processEffects(operation, meta);
}
```

A fallback that still only reads the operation's own fields (not the ledger
meta) doesn't really fix the underlying mistake — but recognizing that would
need this rule to understand what the fallback function's body actually
does, which is out of scope for a syntactic check. This rule accepts the
presence of an explicit `??`/`||` fallback as the line between "guarded" and
"not," the same kind of narrow, syntactic line the other two rules draw.

## Options

```js
{
  rules: {
    'stellar-ingestion/participants-from-envelope': ['error', {
      riskyTypes: ['OperationRecord', 'BaseOperation', 'Operation'],
      riskyNames: ['operation', 'op', 'envelope'],
    }],
  },
}
```

- `riskyTypes` (default shown above — real type names `@stellar/stellar-sdk`
  exports for a decoded operation) — a parameter or variable with one of
  these as its explicit `TSTypeReference` annotation marks its `.type`
  accesses as risky.
- `riskyNames` (default shown above) — a parameter or variable with one of
  these *names*, with no type annotation needed at all. This is the signal
  that actually catches the real grounding example above, which is plain
  JavaScript with no types anywhere — unlike the other two rules, this one
  doesn't require an explicitly-typed codebase to do anything.

## Known limitations

- **Only a top-level `const NAME = {...}` is recognized as a dispatch
  table.** One declared inside a function, imported from another module, or
  passed in as a parameter isn't tracked, so indexing into it is invisible
  to this rule. The real grounding example's table happens to be top-level,
  which is also the common real-world shape (built once, reused per
  ledger), but this rule can't see a table built any other way.
- **No control-flow analysis.** A null/undefined check on the looked-up
  handler *between* the lookup and the call (`if (!fn) return; fn(...)`) is
  not recognized as a guard — only an explicit `??`/`||` fallback *at the
  lookup itself* is. This is deliberate, not an oversight: silently skipping
  an unhandled operation type has the exact same symptom this rule warns
  about (nothing gets reported for that ledger change), so a guard that just
  returns early doesn't actually resolve what the rule is pointing at.
- **Name-based, not scope-based**, the same tradeoff as the other two rules:
  a nested function or variable that shadows a tracked name is a false
  positive or a missed case, depending on which direction the shadowing
  goes.
- **The discriminant must be a literal `.type` access.** `operation['type']`
  (bracket notation) or a differently-named discriminant field isn't
  recognized.
