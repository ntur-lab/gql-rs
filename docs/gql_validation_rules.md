# GQL Validator - Enforced Rules

This reference describes the main semantic checks enforced by the
`gql-rs` AST validator.

## Scope and Dispatch

The validator is executed via `validate_query_ast` and dispatches to:

- Query
- Data
- Next
- Let
- Session
- Transaction
- Catalog

All errors are emitted as `GqlError::Validation` with span information when available.

These rules run automatically through `analyze()` and `DefaultGQLQueryAnalyzer::exec()`.
When using `parse()`, call `QueryAST::validate()` explicitly to apply them.

A validation error without a known source position uses `ErrorContext.span = None`. Diagnostic codes are optional.

## Variable Scope

- Each active scope tracks symbol kinds, known types, nullability and declaration spans.
- Read and mutation clauses validate in source order using the symbols
  already in scope. `RETURN` and `NEXT YIELD` determine visible result bindings.
- Named-call arguments are checked in the caller's scope, including a standalone
  call with an empty scope. Inline bodies use the bindings allowed by their capture specification.

## Statement Rules: Session/Transaction/Catalog

### Session

- A session activity must contain a command. `SESSION SET` cannot follow
  `SESSION RESET` in the same activity.
- `SESSION SET` validates the structured schema or graph reference, a non-empty
  time zone, or a named parameter and its initializer.
- Typed parameter initializers are checked against their declared types when
  known. Table query initializers are also checked for known result arity and
  column types.
- Bare `SESSION RESET` is allowed. A reset that targets a parameter requires
  a non-empty parameter name.

### Transaction

- `START TRANSACTION` rejects repeated or conflicting access modes.
- A `READ ONLY` transaction body rejects a known write. The caller must
  resolve the effects of named procedure calls when they are unknown.

### Catalog/DDL

- DDL block must be non-empty.
- `CREATE GRAPH`: `OR REPLACE` and `IF NOT EXISTS` cannot coexist.
- `CREATE GRAPH TYPE`: `OR REPLACE` and `IF NOT EXISTS` cannot coexist.
- Schema/object names are validated: required fields must be non-empty.
- `OF GRAPH TYPE` and `COPY OF` validate their structured references.
- Inline graph types check declaration names, aliases, labels and properties for
  duplicates. Edge endpoints must reference a local node alias or declare a node type.

### Graph and Binding-Table Expressions

- Catalog path components and object names must be non-empty. The AST
  preserves decoded delimited names and distinguishes home and current graphs.
- Object operands are validated as expressions in the enclosing scope.
- Binding-table query expressions use a nested scope and must be read-only.

## Query Pipeline Rules

### MATCH / Path Pattern

- Path pattern must be non-empty.
- Path variable, when present, must be non-empty.
- Leading and trailing edges can have implicit endpoints in `MATCH`.
- `KEEP` supplies mode and search settings to all top-level paths. Per-path
  search prefixes and conflicting path modes are validation errors with
  `KEEP`. Shortest path search can use `WALK`.
- `ACYCLIC` rejects a repeated named node when the pattern requires an edge
  between its positions. `SIMPLE` permits a common start and end node.
- Numeric repetition bounds must be ordered. The operand of a numeric
  repetition must require at least one edge in every alternative and cannot
  contain another numeric repetition. An explicit upper bound remains finite
  even at the largest supported value. The AST represents `*` as `AtLeast(0)`.
- Parenthesized path markers are unavailable as values. Alternation and
  quantification affect which symbols can be referenced and their types.
  Graph-pattern `YIELD` accepts references to distinct pattern bindings.

See [graph-pattern scope and runtime limits](gql_validator.md#query-validation).

Node/Edge/PropertyMap:

- Node/Edge variable, when present, must be non-empty.
- Property key must be non-empty.
- Labels/properties are validated as expressions.

### LET

- `LET` must contain at least one variable definition.
- Variable name must be non-empty.
- Duplicate names in the same `LET` clause are forbidden.
- `LET VALUE x :: T = expr` (also in inline `LET ... IN ... END`): the initializer must be
  assignable to `T`. Numeric types are interchangeable (range checks happen at runtime),
  datetime types are interchangeable with each other, lists are checked on their element type
  and other types must belong to the same family. A `NOT NULL` type cannot be initialized with
  `NULL`. Inside an inline `LET`, the declared type is the variable's type for the rest of the
  expression.

### FILTER/HAVING

- Condition is semantically validated as an expression.
- Condition must be boolean (or Any/BindingTable in supported cases).
- Aggregate functions are forbidden in `WHERE`/`FILTER`.

### FOR

- Iteration variable must be non-empty.
- Ordinality/offset variable, when present, must be non-empty.

### RETURN

- `RETURN` must contain at least one item.
- `RETURN` alias, when present, must be non-empty.
- Duplicate `RETURN` aliases are forbidden.

### GROUP BY

- `GROUP BY ()` cannot have keys.
- Standard `GROUP BY` must have at least one key.
- Key must be non-empty.
- Key must reference a known variable (scope or `RETURN` alias).
- Non-aggregated variables in `RETURN` must appear in `GROUP BY` (or be represented by an already grouped corresponding
  alias).

### ORDER BY

- At least one item is required.
- Expressions are semantically validated.
- Required sortable type: numeric, string-like, temporal, boolean, or Any.

### LIMIT/OFFSET

- Clause cannot be empty (count or offset is required).
- Page value parameters must be non-empty and prefixed with $.

### Subquery in Pipeline

- FromSubquery validates nested query in isolated scope.
- Projected columns from the subquery are exported to outer scope (alias, variable, derivable property name).

## Set Operation Rules

- Both branches must end with `RETURN` (not `FINISH`).
- Arity must be compatible when inferable.
- Alias signature must be compatible when inferable.
- Per-column type compatibility is enforced when inferable.
- Any is considered compatible.
- Compatible families: numeric, string-like, temporal, homogeneous boolean, path-path, record-record.
- Lists are recursively compatible on element type.
- Union is compatible if all members are compatible with the opposite type.

## Data Rules (DML)

### INSERT

- At least one path pattern is required.
- Path pattern must be non-empty.
- Pattern must start and end with a node.

### SET

For `SET` property/label/variable:

- Target variable must be declared (or a `$-prefixed parameter`, when allowed by flow).
- Value/labels are validated as expressions.

Additional type constraints:

- `SET` property cannot assign BindingTable or Graph.
- `SET` variable cannot assign BindingTable.
- `SET` label must receive string-like, list-like, or Any.

### REMOVE

- Target variable must be declared (or a `$ parameter` in allowed contexts).
- `REMOVE` label validates labels as expressions.

### DELETE

- All expressions in delete clause are semantically validated.

## Expression Rules

### Variables and Property Access

- Variable name must be non-empty.
- Unknown variable is not allowed.
- Property access: object must be non-empty and declared; property must be non-empty.

### Unary

- `NOT` requires `BOOLEAN` (with supported compatibility for Any/string-like/BindingTable in specific language cases).
- Unary + and - require numeric (or Any).

### Binary Operators

- `AND`/`OR`/`XOR`: require `BOOLEAN` when types are known; string-like label expressions are supported.
- +: string+string concatenation is forbidden (use ||).
-
`+ `and `-`: require numeric-numeric or duration-duration, except Any.
- `*`, `/`, `%`, `^`: require numeric-numeric, except Any.
- `||`: requires string-like/path, except Any.
- `<`, `<=`, `>`, `>=`: require comparable operands, except Any.
- `=~/Regex`: requires string-like, except Any.
- `=` and `!=`: allowed (with boolean result inference).

### Functions

Built-in calls are validated through the built-in function registry; the complete list of
functions, signatures, return types and validation limitations is in
[builtin_functions.md](builtin_functions.md). For every registered built-in:

- the argument count must match the registered arity;
- a DISTINCT/ALL set quantifier is only accepted by aggregates;
- aggregates cannot contain nested aggregates (all ten grammar aggregates, including
  `STDDEV_*` and `PERCENTILE_*`), and are rejected in WHERE/FILTER;
- function-specific restrictions apply: element-variable arguments must be variable
  references (`ELEMENT_ID`, `PROPERTY_EXISTS`, `IS_*` predicates, `ALL_DIFFERENT`, `SAME`),
  `PROPERTY_EXISTS` needs a non-empty property name, keyword modifiers must be one of their
  spellings (normal forms, trim specifications, `DURATION_BETWEEN` qualifiers), lengths and
  list trim counts must be non-negative integers, and percentile fractions must lie in
  `[0, 1]`;
- argument types are checked when they are known; unknown types and `NULL` are accepted.

Names that are not registered, including every qualified name, are user-defined functions:
their arguments are validated as expressions, no signature is enforced, and their return
type is unknown.

### CASE

- `CASE` simple: test expression is validated; each `WHEN` value is validated and compatible with test type when
  inferable.
- `CASE` searched: each condition is validated and boolean.
- `THEN`/`ELSE` are semantically validated.

### CAST

- `CAST` validates source expression.
- Typed LIST cast with dynamic parameters cannot be statically validated: error.
- Source-to-target conversion must be compatible according to is_cast_compatible matrix,
  evaluated on the base type of the target `ValueType`.
- `CAST(NULL AS T NOT NULL)` is rejected.
- Only unknown values can be cast to `NULL` or `NOTHING`; `PROPERTY VALUE` accepts any source.
- A `NULL`-typed source (for example `CAST(NULL AS NULL)`) can be cast to any nullable type and
  is rejected, like the `NULL` literal, when the target is `NOT NULL`.
- Types of the same family with different parameters (lengths, fields, closed reference
  descriptions) are compatible; the parameters are checked at runtime.
- Invalid type parameters are rejected earlier, by the builder (`INVALID_TYPE_PARAMETER`,
  see [gql_ast_builder.md](gql_ast_builder.md)).

### Array

- Each element is validated.
- Element types must be mutually compatible (numeric promotion/list recursion/Any).

### Map

- Property key must be non-empty.
- Each value is semantically validated.

### PathConstructor

- Must be non-empty.
- Number of elements must be odd (node, edge, node, ...).
- Only variable references are allowed.
- Referenced variables must be declared (when scope is non-empty).

### WHEN Operand (Advanced CASE Operand)

- Comparison: right expression is validated.
- ValueTypePredicate: target_type is mandatory.
- NormalizedPredicate: normal form, when present, must be non-empty and one of {NFC, NFD, NFKC, NFKD}.
- LabeledPredicate: label_expression is mandatory/non-empty.
- Source/DestinationPredicate: edge reference is mandatory/non-empty and declared (when scope is non-empty).

### CALL Clause

- Procedure name must be non-empty.
- Inline `CALL`:
  - cannot define `YIELD`.
  - textual body must be non-empty.
  - structured statement is mandatory.
  - inline argument scope allows only binding variables.
  - duplicate variables in inline scope are forbidden.
- Named `CALL` cannot contain inline payload.
- Named `CALL` arguments are semantically validated against the current scope, also when it is empty.
- `YIELD`:
  - at least one item,
  - item name must be non-empty,
  - alias must be non-empty,
  - duplicate output names are forbidden,
  - duplicate aliases are forbidden.

## Inferred Type and Conservative Principle

- When a type cannot be reliably inferred, the validator uses Any and applies conservative rules.
- Deterministic incompatibilities are blocked; ambiguous Any cases are tolerated to avoid false positives.
