import type { TSESTree } from '@typescript-eslint/utils';
import { createRule } from '../rule-creator.js';

// The ingestion mistake this rule targets: deriving participants/effects from the
// operation's envelope type instead of the ledger meta. The real-world shape this rule
// is scoped against is a module-level dispatch table keyed by an operation's `type` string,
// looked up and called with no fallback for a type the table's author didn't
// anticipate -- see docs/participants-from-envelope.md for the real (if dormant)
// public library this was found in, and why a CAP can make that table's coverage wrong
// without anyone touching this code at all.
const DEFAULT_RISKY_TYPES = ['OperationRecord', 'BaseOperation', 'Operation'];
const DEFAULT_RISKY_NAMES = ['operation', 'op', 'envelope'];

function typeAnnotationName(id: TSESTree.Identifier): string | null {
  const ann = id.typeAnnotation?.typeAnnotation;
  if (ann?.type === 'TSTypeReference' && ann.typeName.type === 'Identifier') {
    return ann.typeName.name;
  }
  return null;
}

export const rule = createRule({
  name: 'participants-from-envelope',
  meta: {
    type: 'problem',
    docs: {
      description:
        "Flags a handler selected by looking up an operation's envelope type in a dispatch table and called with no fallback for a type the table doesn't cover.",
    },
    schema: [
      {
        type: 'object',
        properties: {
          riskyTypes: { type: 'array', items: { type: 'string' } },
          riskyNames: { type: 'array', items: { type: 'string' } },
        },
        additionalProperties: false,
      },
    ],
    messages: {
      participantsFromEnvelope:
        "A handler is selected from '{{name}}' by looking up {{discriminant}}, then called with no fallback for a type the table doesn't cover. A CAP can let an operation type outside this table produce the exact same ledger-entry change (CAP-0073: a Soroban InvokeHostFunction call created a trustline that a ChangeTrust-only dispatch table never routes to -- see wallet-backend#731). Deriving the fact from the ledger entry changes directly, not from which operation ran, catches this; a lookup table keyed by operation type cannot.",
    },
  },
  defaultOptions: [{ riskyTypes: DEFAULT_RISKY_TYPES, riskyNames: DEFAULT_RISKY_NAMES }],
  create(context, [options]) {
    const riskyTypes = new Set(options.riskyTypes ?? DEFAULT_RISKY_TYPES);
    const riskyNames = new Set(options.riskyNames ?? DEFAULT_RISKY_NAMES);
    // Name-based, not scope-based -- same documented tradeoff as the other two rules.
    const riskyTypedNames = new Set<string>();
    // Populated up front from top-level `const NAME = {...}` declarations (see the
    // Program visitor below), so a dispatch table declared *after* the function that
    // uses it -- the common case, since the table is usually the last thing in the
    // file -- is still recognized when that function's body is visited.
    const dispatchTables = new Set<string>();
    // A local variable assigned straight from an unguarded dispatch-table lookup,
    // pending the call that will actually invoke it. Keeps the lookup's own table
    // name and discriminant text so the eventual report doesn't need to re-walk to
    // the declaration.
    const dispatchResults = new Map<string, { table: string; discriminant: string }>();

    function isRiskyBase(node: TSESTree.Node): boolean {
      if (node.type === 'Identifier') {
        return riskyNames.has(node.name) || riskyTypedNames.has(node.name);
      }
      if (node.type === 'MemberExpression' && !node.computed && node.property.type === 'Identifier') {
        return isRiskyBase(node.object);
      }
      return false;
    }

    // Matches `operation.type`, `op.body.type`, `envelope.operations[i].type`, etc.:
    // any non-computed `.type` access whose ultimate base is a risky name or type.
    function isTypeDiscriminant(node: TSESTree.Node): boolean {
      return (
        node.type === 'MemberExpression' &&
        !node.computed &&
        node.property.type === 'Identifier' &&
        node.property.name === 'type' &&
        isRiskyBase(node.object)
      );
    }

    // Matches `table[operation.type]` where `table` is a known dispatch table (an
    // object literal, by name or inline) and the computed key is a type discriminant.
    function isUnguardedDispatchLookup(node: TSESTree.Node): node is TSESTree.MemberExpression {
      if (node.type !== 'MemberExpression' || !node.computed) return false;
      if (!isTypeDiscriminant(node.property)) return false;
      const obj = node.object;
      return obj.type === 'ObjectExpression' || (obj.type === 'Identifier' && dispatchTables.has(obj.name));
    }

    function discriminantText(node: TSESTree.MemberExpression): string {
      const prop = node.property;
      return prop.type === 'MemberExpression' || prop.type === 'Identifier'
        ? context.sourceCode.getText(prop)
        : "the operation's type";
    }

    function dispatchTableName(lookup: TSESTree.MemberExpression): string {
      return lookup.object.type === 'Identifier' ? lookup.object.name : 'the dispatch table';
    }

    function report(callNode: TSESTree.Node, lookup: TSESTree.MemberExpression): void {
      context.report({
        node: callNode,
        messageId: 'participantsFromEnvelope',
        data: { name: dispatchTableName(lookup), discriminant: discriminantText(lookup) },
      });
    }

    return {
      // Runs first: a dispatch table is almost always declared once, at module scope,
      // and the function that uses it is free to appear before or after it in the
      // file -- JS hoists the binding, so this traversal has to, too.
      Program(node) {
        for (const stmt of node.body) {
          if (stmt.type !== 'VariableDeclaration') continue;
          for (const decl of stmt.declarations) {
            if (decl.id.type === 'Identifier' && decl.init?.type === 'ObjectExpression') {
              dispatchTables.add(decl.id.name);
            }
          }
        }
      },

      Identifier(node) {
        if (!node.typeAnnotation) return;
        const t = typeAnnotationName(node);
        if (t && riskyTypes.has(t)) riskyTypedNames.add(node.name);
      },

      VariableDeclarator(node) {
        if (node.id.type !== 'Identifier' || !node.init) return;
        if (isUnguardedDispatchLookup(node.init)) {
          dispatchResults.set(node.id.name, {
            table: dispatchTableName(node.init),
            discriminant: discriminantText(node.init),
          });
        }
      },

      CallExpression(node) {
        const callee = node.callee;
        if (isUnguardedDispatchLookup(callee)) {
          report(node, callee);
          return;
        }
        if (callee.type === 'Identifier' && dispatchResults.has(callee.name)) {
          const { table, discriminant } = dispatchResults.get(callee.name)!;
          context.report({
            node,
            messageId: 'participantsFromEnvelope',
            data: { name: table, discriminant },
          });
        }
      },
    };
  },
});
