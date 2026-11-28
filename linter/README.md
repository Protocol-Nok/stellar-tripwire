# @protocol-nok/eslint-plugin-stellar-ingestion

ESLint rules that catch ingestion mistakes which have broken real Stellar
indexers. Part of [stellar-tripwire](https://github.com/Protocol-Nok/stellar-tripwire).

The [RFP this answers](https://stellar.gitbook.io/scf-handbook/scf-awards/scf-build/rfp-track)
asks for a linter covering three mistakes: trusting unvalidated fields, missing
depth/size caps on recursive structures, and deriving participants from the
envelope instead of the meta. **This package covers all three.**

## Install

**Not yet published to npm** (tracked in the main repo's `ROADMAP.md`). Until
then, clone this repo and install from the local path:

```sh
git clone https://github.com/Protocol-Nok/stellar-tripwire
cd stellar-tripwire/linter && npm install && npm run build
cd /path/to/your/project
npm install --save-dev /path/to/stellar-tripwire/linter
```

npm's `github:owner/repo#path:subdir` shorthand looks like it should install
straight from a monorepo subdirectory without a local clone, but it doesn't
work for this package as of this writing: npm ignores the `path:` segment and
looks for a `package.json` at the repository root, which this repo (a Rust
workspace) doesn't have.

```js
// eslint.config.js
import stellarIngestion from '@protocol-nok/eslint-plugin-stellar-ingestion';

export default [
  stellarIngestion.configs.recommended,
  // ...your other config
];
```

Or enable the rule individually:

```js
import stellarIngestion from '@protocol-nok/eslint-plugin-stellar-ingestion';

export default [
  {
    plugins: { 'stellar-ingestion': stellarIngestion },
    rules: {
      'stellar-ingestion/missing-depth-cap': 'error',
      'stellar-ingestion/unvalidated-field-as-key': 'error',
      'stellar-ingestion/participants-from-envelope': 'error',
    },
  },
];
```

## Rules

| Rule | What it catches |
|---|---|
| [`missing-depth-cap`](docs/missing-depth-cap.md) | A function that recurses on an `ScVal`, an authorization tree, or similar, with no apparent depth or size guard |
| [`unvalidated-field-as-key`](docs/unvalidated-field-as-key.md) | A memo, muxed account, or Soroban authorization value used directly as a lookup key, with no canonicalization step first |
| [`participants-from-envelope`](docs/participants-from-envelope.md) | A handler selected by looking up an operation's envelope type in a dispatch table, then called with no fallback for a type the table doesn't cover |

## Status

All three RFP-named mistakes are covered:

- ✅ **Missing depth/size caps** — `missing-depth-cap`.
- ✅ **Trusting unvalidated fields** — `unvalidated-field-as-key`. Scoped
  specifically to the key-usage case, built on the RFP's own named
  allow-list (memo, Soroban auth trees, muxed account IDs) rather than
  general-purpose taint analysis.
- ✅ **Deriving participants from the envelope instead of the meta** —
  `participants-from-envelope`. Stalled for a real reason before this: a
  low-false-positive AST pattern for this specific semantic mistake needed
  a real example to check it against, and an earlier GitHub code search
  across TypeScript repositories found none. Research for the
  [per-CAP coverage manifest](https://github.com/Protocol-Nok/stellar-tripwire/blob/main/docs/cap-coverage.md)
  turned one up: a real, public, MIT-licensed Stellar effects-parsing
  library (dormant since 2023, predating Soroban) whose operation-type
  dispatch table has no entry for `invokeHostFunction` at all — see the
  rule's own doc page for the exact source and why this isn't reported as a
  live bug. The rule's test suite includes that real excerpt, flagged
  as-is, not a tidied-up stand-in for it.

See the main repo's [ROADMAP.md](https://github.com/Protocol-Nok/stellar-tripwire/blob/main/ROADMAP.md).

## Known limitations

Documented honestly rather than left for a user to discover. Shared by all
three rules:

- **Name-based, not scope-based.** `missing-depth-cap` detects recursion by
  matching the function's own name as an identifier anywhere in its body.
  `unvalidated-field-as-key` and `participants-from-envelope` each track a
  risky name across the whole file once seen. None of the three does real
  scope resolution, so a nested function or variable that shadows a tracked
  name is a false positive (or a missed case) in any of them.

- **Syntactic typing only, where typing is used at all.** A risky parameter
  or variable is recognized by its explicit type annotation
  (`entry: SorobanAuthorizationEntry`) textually, via
  `@typescript-eslint/parser` without a type-checked project. A destructured
  parameter, an inferred type, or a type imported under an alias is
  invisible to type-based detection in all three rules. `participants-from-envelope`
  is the exception in one direction: it also recognizes a risky *name* with
  no type annotation at all (its default `riskyNames`), which is what lets
  it flag its own real grounding example — a plain JavaScript file with no
  types anywhere.
- **The risky-type (and, for `participants-from-envelope`, risky-name) list
  is configurable but has a default, in all three rules.** See each rule's
  own doc page for its options if your codebase uses different names for
  these shapes.

Each rule's doc page (linked above) covers what's specific to it —
`unvalidated-field-as-key`'s one-hop-only aliasing gap,
`participants-from-envelope`'s top-level-only dispatch-table tracking, and
so on.

## Development

```sh
npm install
npm run build   # tsc -p tsconfig.json
npm test        # compiles test/ and runs node --test against it
npm run lint-self
```
