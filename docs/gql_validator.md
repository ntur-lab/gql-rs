# GQL Validator - Operational Guide

This document describes the semantic validator for the GQL AST.

Current implementation is modular:

- `src/ast/validator/mod.rs`
- `src/ast/validator/context.rs`
- `src/ast/validator/program.rs`
- `src/ast/validator/statements.rs`
- `src/ast/validator/data.rs`
- `src/ast/validator/query.rs`
- `src/ast/validator/pattern.rs`
- `src/ast/validator/expression.rs`

## Purpose

The validator checks semantic consistency of the AST after parsing and builder conversion.

Examples of checks:

- declared variables versus used variables;
- consistency of `RETURN`/`GROUP`/`ORDER`/`LIMIT` clauses;
- aggregation constraints (for example, aggregates in `WHERE`);
- consistency of Session/Transaction/Catalog commands;
- structural validity of patterns and data operations.

## Entry Point
Application code can call `QueryAST::validate()` on an existing AST.
Use `gql_rs::analyze(query)` or `DefaultGQLQueryAnalyzer::exec(query)` to run
validation automatically. `gql_rs::parse(query)` stops after AST construction.

The internal validation entry point is:
- `validate_query_ast(ast)`

The validator dispatches on the program activity. Session activities validate
SET and RESET in source order. Parameter initializers use a scope separate from
procedure-local variables. Declared types are checked against known initializer
types, including arity and known column types for table queries. External
session parameter values retain unknown types until runtime.

START characteristics are checked even on a standalone command. Repeated or
conflicting access modes are reported at the later characteristic. An explicit
`READ ONLY` mode rejects known writes in the body. Runtime resolution handles
calls whose effects are unknown.

Each procedure body starts a local semantic context. Initializers and query
clauses are validated in source order. The context records each symbol's kind,
declared or inferred type, nullability where known, and source span. An unknown
type still represents a declared symbol. Named procedure outputs are unknown
without a signature. A pattern variable introduced by a repetition has a node
or edge type inside the operand and a list of that element type outside it.

A result projection is separate from the query's working scope. `RETURN *`
projects the visible bindings. An explicit `NEXT YIELD` selects columns and
preserves their types through aliases. Missing names are rejected when the
preceding result's names are known, including an empty result. Nested queries
and procedure bodies validate in local scopes and export only their results.
An inline call with a capture list sees the named caller bindings in that
list, with their types. An explicit empty list starts with an empty caller
scope. An omitted capture list inherits the caller scope.
Named procedure arguments are validated against the caller scope,
and `YIELD` aliases are checked for collisions. Column availability and
types depend on the resolved procedure signature.

## Catalog/DDL Validation

Key functions:

- validate_catalog_statement_block
- validate_catalog_statement
- validate_catalog_schema_name
- validate_catalog_object_name
- validate_create_graph_type_clause
- validate_graph_type_source_clause
- validate_graph_expression (typed graph references and embedded operands)
- validate_binding_table_expression (typed table references and nested query scope)

Typical checks:

- non-empty block;
- valid schema/object names;
- illegal combinations (for example, OR REPLACE + IF NOT EXISTS in the same statement);
- consistency of graph type/source clauses.

Nested graph-type validation collects local node aliases before resolving edge
endpoints, so an edge can reference a node type declared later in the same graph
type. It checks duplicate type names, aliases, label and property declarations,
and repeated endpoint pairs within an edge type family. Undirected endpoint pairs
are compared in either order. The declared edge kind must agree with the connector.

## Query Validation

Key functions:

- validate_query
- validate_query_clauses
- validate_set_operation_query
- validate_match_clause
- validate_return_clause_with_aliases
- validate_group_clause
- validate_order_clause
- validate_limit_clause

Important checks:

- used variables must be declared in the current scope;
- non-empty RETURN, consistent/unique aliases;
- GROUP BY consistency with non-aggregated variables in RETURN;
- semantically valid ORDER BY and LIMIT/OFFSET.

The validator checks matches in an optional block in source order using a local
scope. Each match's `WHERE` sees bindings already in scope and bindings from
that match. After the whole block validates, it exports newly introduced
bindings as nullable and preserves the types and nullability of incoming bindings.

Graph-pattern validation builds a scope for each path alternative. Predicates
see bindings in their own alternative and in enclosing scopes. A variable
declared in only some alternatives is nullable at their common exit. The
validator rejects conflicting kinds, scalar/list disagreements, and implicit
joins on conditional or group variables. The question mark creates nullable
singletons. Numeric repetitions create lists even when the bounds allow at most
one match. [Graph Pattern Matching in GQL and SQL/PGQ](https://arxiv.org/abs/2112.06217)

A top-level path binding is available in the graph predicate and subsequent
clauses. Subpath markers have no value binding. Graph-pattern `YIELD` accepts
unique element or top-level path references supplied by the pattern, leaving
existing pipeline bindings in scope. Graph-pattern aliases are syntax errors.
The current grammar also lacks `YIELD NO BINDINGS` and `TEMP`.
[ISO/IEC 39075 grammar](https://standards.iso.org/iso-iec/39075/ed-1/en/ISO_IEC_39075(en).bnf.txt)

`KEEP` supplies path mode and search settings to each top-level path. A path
can specify a compatible mode. Its own search prefix conflicts with `KEEP`.
Local modes constrain parenthesized operands together with their enclosing
restrictions. For finiteness checks the validator assumes `DIFFERENT EDGES`
when the graph match mode is omitted. That mode limits edge reuse across the
graph pattern. With `REPEATABLE ELEMENTS`, an unbounded repetition needs a
restrictive path mode or a selective search.
Actual edge identity across paths, match existence, and selector results depend
on the graph at runtime. The validator does not resolve graph schemas or
implement horizontal aggregation over group variables.
[MGQL operational semantics](https://arxiv.org/abs/2608.24565)

## Aggregations and GROUP BY

Key functions:

- check_no_aggregates_in_where
- validate_non_aggregated_return_variables_in_group_by
- collect_non_aggregated_variable_refs
- collect_non_aggregated_variable_refs_in_case

Main rules:

- no aggregate functions in WHERE/FILTER;
- when GROUP BY is present, non-aggregated variables in RETURN must be grouped or equivalent to valid aliases.

## DML Validation

Key functions:

- validate_insert_statement / validate_insert_pattern
- validate_set_items / validate_set_item
- validate_remove_items / validate_remove_item

The validator visits mutation clauses in pipeline order using the same scope as
read clauses. It validates an explicit result against the final scope. Set
operands and nested query contexts enforce their read-only rules.

Typical checks:

- baseline correctness of set/remove/delete operations;
- consistent property access;
- variable usage consistent with scope.

## Expression Validation

Key functions:

- validate_expression
- validate_case_expression
- validate_call_clause
- validate_page_value

Covers:

- binary/unary expressions;
- function calls (including aggregates), dispatched through the built-in function registry
  (`builtins.rs`, see [builtin_functions.md](builtin_functions.md));
- case/cast/predicates;
- subqueries and call;
- numeric or parameterized pagination values.

## Variable Scope Management

`SemanticContext` tracks typed symbols across `MATCH`, `LET`, `FOR`,
`INSERT` and procedure results. Expression checks use the context at the
clause's position. Projection and capture rules determine which symbols
cross query and procedure boundaries.

## Error Model

Semantic errors are returned as `GqlError::Validation`.

`ErrorContext` contains an optional source span and an optional diagnostic code.
Constructors without position information use `span: None`; `validation_at()` stores the supplied span.

Applications should inspect the variant and structured context instead of extracting positions from the human-readable message.

`GqlError` and `ErrorContext` support Serde serialization and deserialization.

See the [query analyzer guide](query_analyzer.md) for examples.
