# gql-rs roadmap

This roadmap tracks work on the Rust parser, typed AST and semantic validator
toward ISO/IEC 39075:2024 (GQL) conformance. See [Supported features](docs/supported_features.md)
for what the crate handles today and the [changelog](CHANGELOG.md) for released changes.

## Release targets

Dates are planning targets. Follow the [GitHub milestones](https://github.com/ntur-lab/gql-rs/milestones)
for current scope and progress.

| Milestone | Target date | Focus |
| --- | --- | --- |
| [0.1.1](https://github.com/ntur-lab/gql-rs/milestone/8) | 14 Jan 2027 | ANTLR runtime and grammar |
| [0.1.2](https://github.com/ntur-lab/gql-rs/milestone/9) | 31 Jan 2027 | Parsing, diagnostics and query operators |
| [0.1.3](https://github.com/ntur-lab/gql-rs/milestone/10) | 31 Jan 2027 | Name resolution and semantic validation |
| [0.1.4](https://github.com/ntur-lab/gql-rs/milestone/11) | 31 Jan 2027 | Numeric precision, temporal literals and built-ins |
| [0.2.0](https://github.com/ntur-lab/gql-rs/milestone/12) | 31 Jan 2027 | Public AST, Rust API and language compatibility |
| [1.0.0](https://github.com/ntur-lab/gql-rs/milestone/1) | Unscheduled | No issues assigned yet |

Until 1.0.0, patch releases focus on fixes and compatible improvements.
Changes that break the public Rust API, AST or serialized representation
are planned for minor releases.

## 0.1.1 — ANTLR runtime and grammar

The original runtime replacement proposal considered a C++ target ([#5](https://github.com/ntur-lab/gql-rs/issues/5)).
[PR #62](https://github.com/ntur-lab/gql-rs/pull/62) proposes staying with Rust by migrating to
`antlr4rust` 0.6.0 and using native case-insensitive keyword rules.

## 0.1.2 — Parsing, diagnostics and query operators

- **Numbers.** Reject floating-point overflow before it breaks AST JSON round-trips,
  accept lowercase `m` on exact numbers and decode integer separators and radix
  prefixes in pagination and path counts ([#63](https://github.com/ntur-lab/gql-rs/issues/63), [#92](https://github.com/ntur-lab/gql-rs/issues/92), [#69](https://github.com/ntur-lab/gql-rs/issues/69), [#70](https://github.com/ntur-lab/gql-rs/issues/70)).
- **Strings.** Preserve backslashes in no-escape strings, report invalid Unicode
  escapes and support lowercase `x` and multiline byte strings ([#71](https://github.com/ntur-lab/gql-rs/issues/71), [#72](https://github.com/ntur-lab/gql-rs/issues/72), [#93](https://github.com/ntur-lab/gql-rs/issues/93), [#94](https://github.com/ntur-lab/gql-rs/issues/94)).
- **Source locations.** Track individual record fields, prevent overlapping spans
  after multibyte characters and locate out-of-range literals ([#68](https://github.com/ntur-lab/gql-rs/issues/68), [#88](https://github.com/ntur-lab/gql-rs/issues/88), [#90](https://github.com/ntur-lab/gql-rs/issues/90)).
- **Diagnostics.** Explain reserved words used as identifiers and report
  `GROUP BY` errors in a predictable order ([#49](https://github.com/ntur-lab/gql-rs/issues/49), [#89](https://github.com/ntur-lab/gql-rs/issues/89)).
- **Query semantics.** Parse `CREATE GRAPH TYPE … AS COPY OF` as a graph type
  declaration, reject `RETURN * GROUP BY` and infer the result type of list
  concatenation with `||` ([#57](https://github.com/ntur-lab/gql-rs/issues/57), [#96](https://github.com/ntur-lab/gql-rs/issues/96), [#100](https://github.com/ntur-lab/gql-rs/issues/100)).

## 0.1.3 — Name resolution and semantic validation

- **Identifiers.** Preserve delimited names such as `TRUE` and significant
  whitespace. Resolve numeric-looking names through the symbol table ([#67](https://github.com/ntur-lab/gql-rs/issues/67), [#74](https://github.com/ntur-lab/gql-rs/issues/74), [#73](https://github.com/ntur-lab/gql-rs/issues/73)).
- **Output names.** Detect collisions between implicit and explicit projection
  names and reject duplicate fields within a record constructor ([#82](https://github.com/ntur-lab/gql-rs/issues/82), [#87](https://github.com/ntur-lab/gql-rs/issues/87)).
- **Expression types.** Check boolean operands and `IS UNKNOWN` predicates.
  Reject a known invalid operand even when the other operand is dynamic ([#78](https://github.com/ntur-lab/gql-rs/issues/78), [#80](https://github.com/ntur-lab/gql-rs/issues/80), [#79](https://github.com/ntur-lab/gql-rs/issues/79)).
- **Iteration and properties.** Check `FOR` sources, reject property access on
  scalars and verify field names on known closed records ([#75](https://github.com/ntur-lab/gql-rs/issues/75), [#77](https://github.com/ntur-lab/gql-rs/issues/77), [#99](https://github.com/ntur-lab/gql-rs/issues/99)).
- **Graph elements.** Check node and edge roles in predicates, require graph
  element references for `DELETE` and reject label or property redeclarations
  on previously bound `INSERT` nodes ([#81](https://github.com/ntur-lab/gql-rs/issues/81), [#76](https://github.com/ntur-lab/gql-rs/issues/76), [#97](https://github.com/ntur-lab/gql-rs/issues/97)).

## 0.1.4 — Numeric precision, temporal literals and built-ins

- **Numeric precision.** Decide how to handle nonzero approximate literals
  that round to zero. Check exact percentile bounds without rounding to `f64`
  ([#64](https://github.com/ntur-lab/gql-rs/issues/64), [#83](https://github.com/ntur-lab/gql-rs/issues/83)).
- **Temporal values.** Validate statically known dates, times, datetimes and
  duration components ([#85](https://github.com/ntur-lab/gql-rs/issues/85), [#86](https://github.com/ntur-lab/gql-rs/issues/86)).
- **Built-in signatures.** Restrict `SIZE` to lists under ISO GQL semantics
  ([#56](https://github.com/ntur-lab/gql-rs/issues/56)).

## 0.2.0 — Public AST, Rust API and language compatibility

- **AST fidelity.** Distinguish `COUNT(*)` from `COUNT('*')` and preserve the
  difference between a `TRIM` direction and a string argument ([#65](https://github.com/ntur-lab/gql-rs/issues/65), [#66](https://github.com/ntur-lab/gql-rs/issues/66)).
- **Property access.** Represent receivers such as record constructors,
  parameters and chained properties directly in the AST ([#84](https://github.com/ntur-lab/gql-rs/issues/84)).
- **Exact decimals.** Preserve the digits and scale of ordinary decimal
  literals such as `1.50` even without an explicit `M` suffix ([#91](https://github.com/ntur-lab/gql-rs/issues/91)).
- **Public API.** Expose the built-in function catalogue so downstream engines
  can check their coverage without maintaining a separate list ([#59](https://github.com/ntur-lab/gql-rs/issues/59)).
- **Compatibility decisions.** Determine when to require explicit aliases for
  non-variable `RETURN` items and how to handle duration arguments to `SUM`
  and `AVG` under ISO semantics ([#95](https://github.com/ntur-lab/gql-rs/issues/95), [#98](https://github.com/ntur-lab/gql-rs/issues/98)).
