# Query AST - Structural Guide

This document describes the main parts of the AST model and the role of each section.

## File Purpose

The AST model is split in:

- `src/ast/model/query_ast.rs` (entry facade)
- `src/ast/model/nodes/` (typed node definitions)

Logical flow:

1. The ANTLR parser produces the CST.
2. GQLAstBuilder converts CST -> `QueryAST`.
3. AST validator modules apply semantic rules to the AST.

The public `parse()` function performs steps 1 and 2.
`analyze()` also performs step 3. An AST returned by `parse()` has not passed semantic validation.

Applications can invoke `QueryAST::validate()` separately.
Deserializing an AST through Serde does not automatically run this validation either.

## Program and statement blocks

`QueryAST` exposes `body: ProgramBody` and the program `span`. An activity is either
a `SessionActivity` or a `TransactionActivity`, followed by an optional `SESSION CLOSE`.
A standalone `SESSION CLOSE` has its own root variant.

`TransactionActivity` distinguishes a standalone start command, a body with optional
start and end commands, and a standalone end command. The body is a `ProcedureBody`.
This type holds the optional schema context, ordered local definitions, and a
`StatementBlock`. It is also used for nested queries, nested data procedures, and
inline calls.

A `StatementBlock` has one initial statement and a list of explicit `NextContinuation`
nodes. Each continuation carries its own optional `YIELD`, target statement, and span.

### Session commands and transaction characteristics

`SessionActivity.commands` keeps commands in source order. A bare
`SESSION RESET` has target `SessionResetTarget::Unspecified`. Explicit
`PARAMETERS` and `CHARACTERISTICS` preserve whether `ALL` was written.
Specific parameter resets preserve whether `PARAMETER` was written.

A `SessionSetParameterClause` has a parameter name, an optional declared type,
and one typed initializer variant for graph, binding table, or value. The
declared type retains its marker (`TYPED` or `::`) and nullability.
`SESSION SET SCHEMA` uses `SchemaReference`, and time zones hold the decoded
literal value and its span.

`StartTransactionCommand.characteristics` replaces its previous `mode`
field. It preserves every written characteristic and span. Use
`start.access_mode()` to read the access mode of a validated command. The
declared mode and the body's derived `transaction_intent()` serve separate
purposes.

### Migrating from 0.0.x

- The signatures of `parse` and `analyze` still return `QueryAST`.
- Use `ast.single_statement()` for a program consisting of one statement without a
  preamble, explicit transaction commands, continuations, or session closure. For
  general execution, match `ast.body`, then traverse the `ProcedureBody` and its
  statement block in source order. Handle transaction and session commands independently.
- Match `Query::Nested` for a nested query with its own procedure body. Nested
  data procedures use `Statement::Nested`. An inline call now carries its
  structured body in `CallClause::Inline`.
- Serialized programs now have `body` and `span` at the root. For persisted
  0.0.x ASTs, reparse the original GQL to produce the new representation.
  Older ASTs can lack context that cannot be recovered from JSON alone.

- Match `Statement::Query(Query::Basic(clauses))` for a linear data-access statement.
  `BasicQuery` and `QueryStep` were renamed to `QueryClauses` and `QueryClause`.
  `Statement::Data` and the specialized `DataStatement::MatchSet`, `MatchRemove`
  and `MatchDelete` variants were replaced by ordered clauses.
- Serialized linear pipelines use `Query.Basic.pipeline`. For example,
  `MATCH ... INSERT ...` places `Match` and `Insert` entries in that array.
  The old `Data` and synthetic `Next` tags are gone. Source `NEXT` is serialized
  in `StatementBlock.continuations`.
- Handle `result_statement` as an option. JSON uses `null` when the result was
  omitted and retains the `Finish` or `Return` tag when it was explicit.
- Use `transaction_intent()` or `requires_write_tx()` when selecting a transaction
  mode. A pipeline in `Statement::Query` can contain mutations.

## Catalog/DDL Area

Main blocks:

- `CatalogStatementBlock`: list of `CatalogStatement`.
- `CatalogStatement`:
  - `CreateSchema` / `DropSchema`
  - `CreateGraph` / `DropGraph`
  - `CreateGraphType` / `DropGraphType`
  - `Call`

Supporting types:

- `CatalogSchemaName`, `CatalogObjectName`
- `CreateGraphTypeClause` and variants (Open / Of)
- `GraphSourceClause`, `GraphTypeSourceClause`
- `GraphExpression`, `GraphExpressionValue`, and `CatalogObjectReference`

### Graph and binding-table expression migration

Read graph selections in `USE`, catalog statements, and session commands
through `GraphExpression.value`. It distinguishes catalog references, delimited
names, parameters, home and current graphs, object operands, and unqualified
names. Catalog references expose schema, parent segments, and object name as
separate fields. Names can contain punctuation when quoted.

Value positions such as `RETURN` and procedure-call arguments use
`Expression::Graph` and `Expression::BindingTable`. They preserve the same
payloads as typed initializers. A table query is a `BindingTableExpressionValue::Query`
with its nested procedure body, and can project multiple columns. Object
operands retain the distinction between `VARIABLE`, parenthesized, and other
primary forms. Match on the typed variants instead of interpreting source text.

In a value position, a slash after a table reference can be parsed as
division. To use a multi-segment catalog path in that case, bind it first
(`TABLE t = /example/result_table RETURN TABLE t`).

### Graph type AST migration

Inline graph types contain ordered `ElementTypeSpecification` entries with
typed node and edge declarations. Their shared `ElementTypeFiller` carries
separate label and key-label sets and optional property declarations. An
explicit bare `IMPLIES` has an empty key-label set.

Edge declarations expose the declared kind, direction and semantic source and
destination. For a left-pointing connector, the source is written on the right.
An endpoint is a local alias or an inline node type.

The former `text`, `source_alias`, `destination_alias` and `directed` fields
were replaced by these structures. Property declarations expose a required
`ValueType` under `value_type`, with nullability and any nested type metadata.
The optional `marker` distinguishes `TYPED` from `::`. Reparse stored GQL to
migrate previous serialized ASTs. Catalog build failures return an error.

## Session and transaction commands

`SessionActivity` retains ordered SET and RESET commands with individual spans.
`StartTransactionCommand` retains its access mode and span. The remaining
command payload work is tracked by #17.

## Query Area

Main types:

- `Query`
  - Basic(QueryClauses)
  - Nested(NestedQuery)
  - SetOperation(SetOperation)
- `QueryClauses`
  - pipeline
  - result_statement (optional RETURN or FINISH)
  - span
- `QueryClause`
  - Match / Let / Filter / Having / For / Page
  - Call / DataModifyingCall / UseGraph / FromSubquery
  - Insert / Set / Remove / Delete
- `PrimitiveResultStatement`
  - Finish / Return

Query completion types:

- `ReturnClause`, `ReturnItem`, `DistinctQualifier`
- `GroupClause`, `GroupKey`
- `OrderClause`, `OrderItem`, `OrderDirection`, `NullsOrdering`
- `LimitClause`, `PageValue`

## Mutation clause payloads

- InsertStatement, SetStatement, SetItem
- RemoveStatement, RemoveItem
- DeleteStatement, DeleteClause
- CallStatement, CallClause

### Procedure call AST migration

Match `CallClause::Named` for named calls. Its `reference` holds either a
structured catalog reference or a substituted parameter. Arguments carry
their expression and span, and each `YIELD` item preserves the source column
and alias spans.

Match `CallClause::Inline` for inline calls. Its `body` is a complete
`ProcedureBody`. An omitted `captures` inherits the caller scope, `CALL ()`
starts with no caller bindings, and `CALL (x)` imports only `x` with its type.
Inline calls expose the body's projected output. The current grammar provides
an explicit `YIELD` clause only for named calls.

A named call requires runtime resolution of its signature and effects.
`TransactionIntent::Unknown` identifies that uncertainty when no write is
already known. Its `requires_write_tx()` is conservative until the caller can
resolve the procedure.

## Pattern Matching Area

For `MATCH`/`INSERT` patterns:

- MatchClause, MatchClauseItem, WhereClause
- PathPattern, PatternElement, Node, Edge
- EdgeDirection, PathMode, PathSearch, PathQuantifier
- PropertyMap, PropertyItem

A `MatchClauseItem` carries the graph match mode, `KEEP` prefix, graph
`WHERE` and explicit `YIELD` items. `PathPattern.elements` represents a single
sequence. For an alternation, traverse `PathPattern.alternation.alternatives`,
which contains each operand once. Each operand can contain further groups.

`PatternElement::Group` holds a parenthesized subpath, its local mode and binding,
and its predicate. `PatternElement::Quantified` wraps a complete primary. A
quantifier on a single edge remains in `Edge.quantifier`.
`PatternElement::Simplified` holds its default direction and a recursive expression
containing concatenation, alternation, conjunction, groups, direction overrides,
negation and quantification.

### Graph pattern AST migration

- Read graph-pattern `WHERE` from `MatchClauseItem.where_clause`. An explicit
  `FILTER` or a separate `SELECT` predicate still has its own representation.
- Traverse grouped and quantified nodes recursively. A quantifier after a group
  belongs to the group operand, whose edges keep their own quantifiers.
- Read simplified paths from `PatternElement::Simplified`. This replaces the
  `simplified_pattern` text and the synthesized node/edge sequences. A multihop
  alternative keeps its complete operand sequence.
- Edge direction now distinguishes either orientation, either orientation or undirected, and any direction.
- Counted path searches represent the count as a literal or a parameter.
  Reparse original GQL to regenerate serialized ASTs that flattened these constructs.

## Expression and Type System Area

Expression core:

- Expression (variable, literal, binary/unary, function call, case, cast, subquery, property access, predicates, etc.)
- Operator
- Literal (string, integer, float, exact decimal, bytes, boolean, null, date, time, datetime, duration, ...)
- ArrayExpression, map literals, inline LET, path constructors, and WHEN operands

Type system:

- ValueType (declared type: base `TypeSpec` plus `not_null`), FieldType
- TypeSpec, IntegerSize, FloatSize, DurationQualifier
- GraphTypeSpec, VertexTypeSpec, EdgeTypeSpec
- LabelExpression, LabelTerm, LabelFactor
- PropertyTypeList, PropertyTypeDecl

This section enables advanced parsing and semantic validation (aggregations, casts, predicates, GROUP BY checks).

## Model Conventions

- Every AST node is serializable/deserializable through `serde`.
- Enum variants are used to keep the model extensible.
- Unsupported or invalid catalog mappings return an AST construction error.

AST source ranges and listener diagnostic points serve different purposes.
Lexer/parser diagnostics use a zero-width `Span` to identify the error position, including EOF. Error contexts use `None` when no position is known; this does not change the representation of spans stored directly in AST nodes.

## Transaction Intent

`QueryAST::transaction_intent()` derives one of four execution requirements:

- `ReadOnly`
- `DataWrite`
- `CatalogWrite`
- `DataAndCatalogWrite`

The intent combines requirements across the procedure body, including continuations
and nested bodies. A data statement contributes a data write, and a catalog statement
contributes a catalog write. Use `ast.transaction_intent().requires_write_tx()`
for a boolean check.
