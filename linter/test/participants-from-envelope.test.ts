import { RuleTester } from '@typescript-eslint/rule-tester';
import { test, after } from 'node:test';
import { rule } from '../src/rules/participants-from-envelope.js';

RuleTester.describe = (_name, fn) => fn();
RuleTester.it = (name, fn) => test(name, fn);
RuleTester.itOnly = test.only;
RuleTester.afterAll = after;

const ruleTester = new RuleTester();

ruleTester.run('participants-from-envelope', rule, {
  valid: [
    // Guarded: an explicit fallback handler at the lookup site is a real difference
    // from an absent one, so this is exempted -- see the rule's own comment on why.
    `
    const effectProcessorMap = { changeTrust: processChangeTrust };
    function analyzeOperationEffects(operation, meta) {
      const processEffects = effectProcessorMap[operation.type] ?? genericHandler;
      return processEffects(operation, meta);
    }
    `,
    // Derives the fact from the ledger entry changes directly -- no operation-type
    // dispatch table anywhere -- which is exactly the pattern this rule wants to see.
    `
    function trustlineCreated(operation, changes) {
      return changes.find((c) => c.type === 'trustline' && c.action === 'created');
    }
    `,
    // The computed key isn't a \`.type\` access at all, so this isn't the risky shape --
    // an ordinary lookup table keyed by something else entirely.
    `
    const handlers = { a: fnA, b: fnB };
    function run(operation, key) {
      return handlers[key](operation);
    }
    `,
    // \`externalMap\` is a parameter, not a \`const NAME = {...}\` declared in this file,
    // so it's never recognized as a dispatch table -- a known limitation (see docs),
    // not a claim that this code is actually safe.
    `
    function run(operation, externalMap) {
      return externalMap[operation.type](operation);
    }
    `,
  ],
  invalid: [
    {
      // The real shape this rule is scoped against: a module-level dispatch table
      // keyed by operation type, looked up into a local variable, called two lines
      // later -- modeled on a real, public Stellar effects-parsing library (see
      // docs/participants-from-envelope.md) whose dispatch table has no entry for
      // \`invokeHostFunction\` at all. No type annotations anywhere: the \`operation\`
      // name alone is enough to flag it, which is the point -- this bug doesn't only
      // live in explicitly-typed code.
      code: `
      const effectProcessorMap = { changeTrust: processChangeTrust, payment: processPayment };
      function analyzeOperationEffects(operation, meta) {
        const processEffects = effectProcessorMap[operation.type];
        return processEffects(operation, meta);
      }
      `,
      errors: [
        {
          messageId: 'participantsFromEnvelope',
          data: { name: 'effectProcessorMap', discriminant: 'operation.type' },
        },
      ],
    },
    {
      // Same shape, but the risky identifier is recognized by its TS type annotation
      // instead of its name, and the lookup is called directly with no intermediate
      // variable.
      code: `
      const handlers = { changeTrust: onChangeTrust };
      function run(op: OperationRecord, changes: unknown[]) {
        return handlers[op.type](changes);
      }
      `,
      errors: [
        { messageId: 'participantsFromEnvelope', data: { name: 'handlers', discriminant: 'op.type' } },
      ],
    },
    {
      // An inline, anonymous dispatch table -- no name to report, so the message
      // falls back to a generic label instead of a blank one.
      code: `
      function run(operation, changes) {
        return ({ changeTrust: onChangeTrust })[operation.type](changes);
      }
      `,
      errors: [
        {
          messageId: 'participantsFromEnvelope',
          data: { name: 'the dispatch table', discriminant: 'operation.type' },
        },
      ],
    },
    {
      // Not a synthetic example: this is the real shape, trimmed for length but
      // otherwise verbatim, from a real public Stellar effects-parsing library --
      // hawthorne-abendsen/tx-meta-effects-parser (stellar.expert's own effects
      // parser), src/tx-effects-analyzer.js, commit 845a65c, MIT licensed
      // (Copyright (c) 2022 StellarExpert Team). Its destructured `{operation, ...}`
      // parameter is handled the same as a plain one -- the rule only looks at how
      // `operation` is *used*, not how the parameter was bound. `effectProcessorMap`
      // has no `invokeHostFunction` key anywhere (confirmed: there's no mention of
      // it, or of "soroban", in the entire repo as of this commit, which predates
      // CAP-0073), so this is the exact pattern this rule exists to flag -- found by
      // research, not invented to make a tidy test case.
      code: `
      function analyzeOperationEffects({operation, meta, result}) {
          if (!operation.source)
              throw new Error('Operation source is not defined')
          const processEffects = effectProcessorMap[operation.type]
          const changes = parseLedgerEntryChanges(meta)
          operation.effects = processEffects({
              operation,
              changes,
              result
          })
          return operation.effects
      }

      const effectProcessorMap = {
          createAccount: processCreateAccountEffects,
          payment: processPaymentEffects,
          setOptions: processSetOptionsEffects,
          changeTrust: processChangeTrustEffects,
          allowTrust: processAllowTrustEffects,
          manageData: processManageDataEffects,
          clawback: processClawbackEffects
      }
      `,
      errors: [
        {
          messageId: 'participantsFromEnvelope',
          data: { name: 'effectProcessorMap', discriminant: 'operation.type' },
        },
      ],
    },
  ],
});
