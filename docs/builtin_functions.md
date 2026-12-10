# Built-in Functions

This page lists every built-in function form admitted by the repository grammar, as
recorded in the built-in function registry (`src/ast/validator/builtins.rs`). The
registry is the single source of truth for built-in signature metadata: validation and
return-type inference of built-in calls are dispatched exclusively through it.

## How calls are classified

The AST builder produces every built-in function form as an `Expression::FunctionCall`
whose `name` is the canonical upper-case name listed below. This includes ordinary
functions, aggregates, function-like predicates (`n IS LABELED Person` becomes
`IS_LABELED`) and CASE abbreviations (`COALESCE`, `NULLIF`).

When the validator meets a function call it looks the name up in the registry:

- **Registered name** (unqualified, case-insensitive): the call is a built-in. Its argument
  count, set quantifier, function-specific restrictions, argument types (where known) and
  nested aggregates are checked, and its return type follows the registry rule.
- **Any other name**, including every qualified name such as `schema.floor`: the call is a
  user-defined function. Its arguments are validated as ordinary expressions, no signature is
  enforced, and its return type is unknown.

Type constraints are only enforced when the argument type is known. A call is never
rejected solely because an argument type is unknown (for example a property access or an
untyped variable), and `NULL` is accepted wherever a value is expected.

## Registry

Arity is the number of arguments in the AST node. Keyword modifiers that the AST carries
as string-literal arguments are listed among the arguments (`NORMALIZE`'s normal form,
`DURATION_BETWEEN`'s qualifier, `TRIM`'s trim specification).

| Function | Family | Grammar keyword(s) | Arity | Arguments | Modifiers | Return type | Validation |
|---|---|---|---|---|---|---|---|
| `COUNT` | Aggregate | COUNT | 1 | any | DISTINCT / ALL | INTEGER | Complete |
| `SUM` | Aggregate | SUM | 1 | numeric or duration | DISTINCT / ALL | type of argument 1 | Complete |
| `AVG` | Aggregate | AVG | 1 | numeric or duration | DISTINCT / ALL | FLOAT, or DURATION for durations | Complete |
| `MIN` | Aggregate | MIN | 1 | any | DISTINCT / ALL | type of argument 1 | Partial — comparability is unchecked |
| `MAX` | Aggregate | MAX | 1 | any | DISTINCT / ALL | type of argument 1 | Partial — comparability is unchecked |
| `COLLECT_LIST` | Aggregate | COLLECT_LIST | 1 | any | DISTINCT / ALL | LIST<type of argument 1> | Complete |
| `STDDEV_SAMP` | Aggregate | STDDEV_SAMP | 1 | numeric | DISTINCT / ALL | FLOAT | Complete |
| `STDDEV_POP` | Aggregate | STDDEV_POP | 1 | numeric | DISTINCT / ALL | FLOAT | Complete |
| `PERCENTILE_CONT` | Aggregate | PERCENTILE_CONT | 2 | numeric, numeric in [0, 1] | DISTINCT / ALL | FLOAT | Complete |
| `PERCENTILE_DISC` | Aggregate | PERCENTILE_DISC | 2 | numeric, numeric in [0, 1] | DISTINCT / ALL | type of argument 1 | Complete |
| `ABS` | Numeric | ABS | 1 | numeric or duration | — | type of argument 1 | Complete |
| `MOD` | Numeric | MOD | 2 | numeric, numeric | — | common argument type | Complete |
| `FLOOR` | Numeric | FLOOR | 1 | numeric | — | type of argument 1 | Complete |
| `CEIL` | Numeric | CEIL / CEILING | 1 | numeric | — | type of argument 1 | Complete |
| `SQRT` | Numeric | SQRT | 1 | numeric | — | FLOAT | Complete |
| `POWER` | Numeric | POWER | 2 | numeric, numeric | — | FLOAT | Complete |
| `EXP` | Numeric | EXP | 1 | numeric | — | FLOAT | Complete |
| `LN` | Numeric | LN | 1 | numeric | — | FLOAT | Complete |
| `LOG10` | Numeric | LOG10 | 1 | numeric | — | FLOAT | Complete |
| `LOG` | Numeric | LOG_KW | 2 | numeric, numeric | — | FLOAT | Complete |
| `SIN` | Numeric | SIN | 1 | numeric | — | FLOAT | Complete |
| `COS` | Numeric | COS | 1 | numeric | — | FLOAT | Complete |
| `TAN` | Numeric | TAN | 1 | numeric | — | FLOAT | Complete |
| `COT` | Numeric | COT | 1 | numeric | — | FLOAT | Complete |
| `SINH` | Numeric | SINH | 1 | numeric | — | FLOAT | Complete |
| `COSH` | Numeric | COSH | 1 | numeric | — | FLOAT | Complete |
| `TANH` | Numeric | TANH | 1 | numeric | — | FLOAT | Complete |
| `ASIN` | Numeric | ASIN | 1 | numeric | — | FLOAT | Complete |
| `ACOS` | Numeric | ACOS | 1 | numeric | — | FLOAT | Complete |
| `ATAN` | Numeric | ATAN | 1 | numeric | — | FLOAT | Complete |
| `DEGREES` | Numeric | DEGREES | 1 | numeric | — | FLOAT | Complete |
| `RADIANS` | Numeric | RADIANS | 1 | numeric | — | FLOAT | Complete |
| `CHAR_LENGTH` | Character string | CHAR_LENGTH | 1 | string | — | INTEGER | Complete |
| `CHARACTER_LENGTH` | Character string | CHARACTER_LENGTH | 1 | string | — | INTEGER | Complete |
| `UPPER` | Character string | UPPER | 1 | string | — | STRING | Complete |
| `LOWER` | Character string | LOWER | 1 | string | — | STRING | Complete |
| `LTRIM` | Character string | LTRIM | 1–2 | each: string | — | STRING | Complete |
| `RTRIM` | Character string | RTRIM | 1–2 | each: string | — | STRING | Complete |
| `BTRIM` | Character string | BTRIM | 1–2 | each: string | — | STRING | Complete |
| `NORMALIZE` | Character string | NORMALIZE | 1–2 | string, NFC/NFD/NFKC/NFKD | — | STRING | Complete |
| `BYTE_LENGTH` | Byte string | BYTE_LENGTH | 1 | byte string | — | INTEGER | Complete |
| `OCTET_LENGTH` | Byte string | OCTET_LENGTH | 1 | byte string | — | INTEGER | Complete |
| `LEFT` | Character or byte string | LEFT | 2 | string or byte string, non-negative integer | — | STRING or BYTES (as argument 1) | Complete |
| `RIGHT` | Character or byte string | RIGHT | 2 | string or byte string, non-negative integer | — | STRING or BYTES (as argument 1) | Complete |
| `TRIM` | Character or byte string | TRIM | 1–3 | String form takes [spec] [char] source. List form takes a list and a non-negative integer. | — | STRING/BYTES, or the list type | Partial — some forms share the same argument shape. [Details](#validation-limitations-by-signature-family) |
| `SIZE` | List | SIZE | 1 | list, string, path or binding table | — | INTEGER | Complete |
| `CARDINALITY` | List | CARDINALITY | 1 | list, string, path or binding table | — | INTEGER | Complete |
| `ELEMENTS` | Path | ELEMENTS | 1 | path | — | LIST<ANY> | Complete |
| `PATH_LENGTH` | Path | PATH_LENGTH | 1 | path | — | INTEGER | Complete |
| `CURRENT_DATE` | Temporal | CURRENT_DATE | 0 | — | — | DATE | Complete |
| `DATE` | Temporal | DATE | 0–1 | string or record | — | DATE | Partial — the contents of temporal strings and the fields of temporal records are not checked |
| `CURRENT_TIME` | Temporal | CURRENT_TIME | 0 | — | — | ZONED TIME | Complete |
| `ZONED_TIME` | Temporal | ZONED_TIME | 0–1 | string or record | — | ZONED TIME | Partial — the contents of temporal strings and the fields of temporal records are not checked |
| `LOCAL_TIME` | Temporal | LOCAL_TIME | 0–1 | string or record | — | LOCAL TIME | Partial — the contents of temporal strings and the fields of temporal records are not checked |
| `CURRENT_TIMESTAMP` | Temporal | CURRENT_TIMESTAMP | 0 | — | — | ZONED DATETIME | Complete |
| `ZONED_DATETIME` | Temporal | ZONED_DATETIME | 0–1 | string or record | — | ZONED DATETIME | Partial — the contents of temporal strings and the fields of temporal records are not checked |
| `LOCAL_TIMESTAMP` | Temporal | LOCAL_TIMESTAMP | 0 | — | — | LOCAL DATETIME | Complete |
| `LOCAL_DATETIME` | Temporal | LOCAL_DATETIME | 0–1 | string or record | — | LOCAL DATETIME | Partial — the contents of temporal strings and the fields of temporal records are not checked |
| `DURATION` | Duration | DURATION | 1 | string or record | — | DURATION | Partial — the contents of temporal strings and the fields of temporal records are not checked |
| `DURATION_BETWEEN` | Duration | DURATION_BETWEEN | 2–3 | date/time/datetime, date/time/datetime, YEAR TO MONTH / DAY TO SECOND | — | DURATION (with qualifier) | Complete |
| `ELEMENT_ID` | Graph element / predicate | ELEMENT_ID | 1 | element variable | — | STRING | Complete |
| `PROPERTY_EXISTS` | Graph element / predicate | PROPERTY_EXISTS | 2 | element variable, property name | — | BOOLEAN | Complete |
| `IS_LABELED` | Graph element / predicate | LABELED / COLON | 2 | element variable, label expression | — | BOOLEAN | Complete |
| `IS_DIRECTED` | Graph element / predicate | DIRECTED | 1 | element variable | — | BOOLEAN | Complete |
| `IS_SOURCE_OF` | Graph element / predicate | SOURCE | 2 | element variable, element variable | — | BOOLEAN | Complete |
| `IS_DESTINATION_OF` | Graph element / predicate | DESTINATION | 2 | element variable, element variable | — | BOOLEAN | Complete |
| `ALL_DIFFERENT` | Graph element / predicate | ALL_DIFFERENT | ≥ 2 | each: element variable | — | BOOLEAN | Complete |
| `SAME` | Graph element / predicate | SAME | ≥ 2 | each: element variable | — | BOOLEAN | Complete |
| `IS_NORMALIZED` | Character string | NORMALIZED | 1–2 | string, NFC/NFD/NFKC/NFKD | — | BOOLEAN | Complete |
| `COALESCE` | CASE abbreviation | COALESCE | ≥ 2 | each: any | — | common argument type | Partial — checks compatibility of known argument types |
| `NULLIF` | CASE abbreviation | NULLIF | 2 | each: any | — | type of argument 1 | Partial — comparability is unchecked |
| `SESSION_USER` | Session | SESSION_USER | 0 | — | — | STRING | Complete |

## Validation limitations by signature family

`SemanticContext` propagates known binding types through the query pipeline.
`ELEMENTS` and `PATH_LENGTH` can check a top-level path binding. Functions
that require a single graph element reject a group binding of a known list
type. Property types can remain unknown when they depend on the graph schema.
[Validator guide](gql_validator.md#variable-scope-management)

- `TRIM(spec FROM source)` and `TRIM('x' FROM source)` share a two-argument
  shape. The validator recognizes `TRIM(list, count)` when the first argument
  has a known list type.
- Temporal constructors check whether their argument has the expected string
  or record type. String contents and record fields are unchecked.
- An unqualified name matching a built-in, including a delimited name such
  as `"IS_DIRECTED"(e)`, follows the built-in signature because
  `FunctionCall` stores the name without the grammar origin.
- `COUNT(*)` uses one `Literal::String("*")` argument.
- Calls to `COLLECT_SET` are treated as user-defined calls because the grammar
  has no built-in `COLLECT_SET` form.

## Expressions that fail explicitly

The AST models a property reference by binding variable name. Property
references on other expressions, such as `n.address.city`, `$p.name`, and
`(1 + 2).x`, fail with `GqlError::Parse` and diagnostic code
`GqlError::UNSUPPORTED_CONSTRUCT`.

Related representations chosen with the existing AST:

- `DATE '...'`, `TIME '...'` and `DATETIME '...'` / `TIMESTAMP '...'` literals become
  `Literal::Date`, `Literal::Time` and `Literal::DateTime` with the decoded string;
  `DURATION '...'` becomes `Literal::Duration`. Byte string literals `X'...'` become
  `Literal::Bytes` and exact numeric literals with the `M` suffix become `Literal::Decimal`
  (issue #10).
- `UNKNOWN` becomes `Literal::Null`, the null value of the boolean type.
- `SESSION_USER` becomes a niladic `SESSION_USER` built-in call.
- Graph and table expressions use `Expression::Graph` and
  `Expression::BindingTable`. These nodes carry catalog, parameter, and
  object operands, as well as current or home graph forms where allowed.
  [AST guide](gql_query_ast.md#graph-and-binding-table-expressions)
