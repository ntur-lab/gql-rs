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
For a program with one unadorned statement, `ast.single_statement()` provides
direct access to it.

Every program without session commands is a `TransactionActivity`, even when it
does not start a transaction explicitly. A plain query is a
`TransactionActivity::WithBody` with `start: None` and `end: None`: the
transaction is the implicit one in which the query runs.

Example: `MATCH (n:Person) RETURN n.name AS name NEXT RETURN count(name) AS total`

```text
ProgramBody::Activity
└── activity: Transaction(WithBody { start: None, end: None })
    └── body: ProcedureBody
        └── statements: StatementBlock
            ├── first: Statement::Query(Basic(QueryClauses))
            │   ├── pipeline: [Match]
            │   └── result_statement: Return [n.name AS name]
            └── continuations: [NextContinuation]
                └── statement: Statement::Query(Basic(QueryClauses))
                    ├── pipeline: []
                    └── result_statement: Return [COUNT(name) AS total]
```

## Session and transaction commands

`SessionActivity.commands` keeps commands in source order. A bare
`SESSION RESET` has target `SessionResetTarget::Unspecified`. Explicit
`PARAMETERS` and `CHARACTERISTICS` preserve whether `ALL` was written.
Specific parameter resets preserve whether `PARAMETER` was written.

A `SessionSetParameterClause` has a parameter name, an optional declared type,
and one typed initializer variant for graph, binding table, or value. The
declared type retains its marker (`TYPED` or `::`) and nullability.
`SESSION SET SCHEMA` uses `SchemaReference`, and time zones hold the decoded
literal value and its span.

Example: `SESSION SET VALUE $limit = 10`

```text
ProgramBody::Activity
└── activity: Session(SessionActivity)
    └── commands: [Set]
        └── clause: Parameter(SessionSetParameterClause)
            ├── parameter_name: limit
            └── initializer: Value(Literal::Integer(10))
```

`StartTransactionCommand.characteristics` preserves every written
characteristic and span. Use
`start.access_mode()` to read the access mode of a validated command. The
declared mode and the body's derived `transaction_intent()` serve separate
purposes.

Example: `START TRANSACTION READ ONLY MATCH (n) RETURN n COMMIT`

```text
ProgramBody::Activity
└── activity: Transaction(WithBody)
    ├── start: StartTransactionCommand
    │   └── characteristics: [AccessMode(ReadOnly)]
    ├── body: ProcedureBody (MATCH (n) RETURN n)
    └── end: Commit
```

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

### Graph and binding-table expressions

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

### Graph type declarations

Inline graph types contain ordered `ElementTypeSpecification` entries with
typed node and edge declarations. Their shared `ElementTypeFiller` carries
separate label and key-label sets and optional property declarations. An
explicit bare `IMPLIES` has an empty key-label set.

Edge declarations expose the declared kind, direction and semantic source and
destination. For a left-pointing connector, the source is written on the right.
An endpoint is a local alias or an inline node type.

Property declarations expose a required
`ValueType` under `value_type`, with nullability and any nested type metadata.
The optional `marker` distinguishes `TYPED` from `::`. Catalog build failures
return an error.

## Query pipeline

`QueryClauses.pipeline` stores ordered `QueryClause` values for reads and
mutations. For example, `MATCH ... INSERT ...`
produces `Match` and `Insert` entries in the serialized statement's
`Query.Basic.pipeline` array. Read an explicit `RETURN` or `FINISH` from
`result_statement`, which is `null` in JSON when omitted.

Example: `MATCH (a:Person) INSERT (a)-[:KNOWS]->(:Person {name: 'Ann'}) RETURN a`

```text
Statement::Query(Basic(QueryClauses))
├── pipeline
│   ├── Match   (a:Person)
│   └── Insert  (a)-[:KNOWS]->(:Person {name: 'Ann'})
└── result_statement: Return [a]
```

`Query::Nested` carries a nested query's procedure body, and
`Statement::Nested` carries a nested data procedure. Source `NEXT` appears in
`StatementBlock.continuations`.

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

## Procedure calls

Match `CallClause::Named` for named calls. Its `reference` holds either a
structured catalog reference or a substituted parameter. Arguments carry
their expression and span, and each `YIELD` item preserves the source column
and alias spans.

Match `CallClause::Inline` for inline calls. Its `body` is a complete
`ProcedureBody`. An omitted `captures` inherits the caller scope, `CALL ()`
starts with no caller bindings, and `CALL (x)` imports only `x` with its type.
Inline calls expose the body's projected output. The current grammar provides
an explicit `YIELD` clause only for named calls.

Example: `MATCH (p:Person) CALL (p) { MATCH (p)-[:KNOWS]->(f) RETURN count(f) AS friends } RETURN p, friends`

```text
pipeline
├── Match  (p:Person)
└── Call(CallClause::Inline(InlineProcedureCall))
    ├── captures: [p]
    └── body: ProcedureBody
        └── MATCH (p)-[:KNOWS]->(f) RETURN count(f) AS friends
```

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

`MatchClause::Required` holds one graph pattern in `pattern`.
`MatchClause::Optional` holds an ordered list of matches in `matches`.
The list is one optional unit. If the block produces no match, all bindings
introduced in it are null. A plain `OPTIONAL MATCH` uses the same representation
with one required match inside. Nested optional operands keep their own boundaries.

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

### Graph pattern fields

- Read graph-pattern `WHERE` from `MatchClauseItem.where_clause`. An explicit
  `FILTER` or a separate `SELECT` predicate still has its own representation.
- Traverse grouped and quantified nodes recursively. A quantifier after a group
  belongs to the group operand, whose edges keep their own quantifiers.
  The two forms below are different patterns:

  ```text
  (a)-[r:KNOWS]->{1,3}(b)        Edge { id: r, quantifier: Range { min: 1, max: 3 } }
                                 the quantifier repeats the edge only

  (a) (-[r:KNOWS]->(b)){1,3}     Quantified(QuantifiedPath {
                                   operand: Group(-[r:KNOWS]->(b)),
                                   quantifier: Range { min: 1, max: 3 } })
                                 the quantifier repeats the whole group, node included
  ```
- `PathQuantifier::AtLeast(0)` represents `*` and `{0,}`. Finite quantifiers
  retain their explicit bounds.
- Read simplified paths from `PatternElement::Simplified`. A multihop
  alternative keeps its complete operand sequence.
- Edge direction distinguishes either orientation, either orientation or
  undirected, and any direction.
- Counted path searches represent the count as a literal or a parameter.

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

`QueryAST::transaction_intent()` derives an execution requirement:

- `ReadOnly`
- `DataWrite`
- `CatalogWrite`
- `DataAndCatalogWrite`
- `Unknown` when an unresolved call can affect the requirement

The intent combines requirements across the procedure body, including continuations
and nested bodies. A data statement contributes a data write, and a catalog statement
contributes a catalog write. For a boolean decision, use
`ast.transaction_intent().requires_write_tx()`, which treats unknown intent
conservatively.
