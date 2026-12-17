# Core Vectrune Language

This page captures the current mental model for authoring `.rune` files.

## File shape

Vectrune documents are organized into sections introduced with `@`.
Examples include:
- `@App`
- `@Schema/User`
- `@Route/GET /users`
- `@Websocket/ws`
- `@Frontend`
- `@Page/home`
- `@Component/HeroBanner`
- `@Style/site`
- `@Logic/site`
- `@Module/Wallet`
- `@Type/Pet`

Within sections, common constructs are:
- key-value pairs like `name = User API`
- series blocks like `run:` with indented steps
- records introduced with `+` in data-oriented sections

## Ordered document declarations and `<-`

In addition to the existing section maps and indented series, the parser
retains ordered source declarations. Blocks can nest and repeat, and a block
or a standalone name can have a postfix `<-` declaration:

```rune
@Example
Group {
    Item { label = "First" }
    Item { label = it.label } <- item in items
}
answer <- stdio
```

The ordered tree retains the two `Item` blocks separately. The second is an
arrow node whose left side is the block and whose right side is the unevaluated
source text `item in items`. Likewise, `answer <- stdio` has a text left side
and `stdio` on the right. Assignment values retain their source spelling,
including quotes. Declarations from imports are retained alongside their source
file and in loading order. Separate a block header from its opening brace with
whitespace. A header may include additional tokens such as `Group role="list"`;
a leading `name = ...` remains an assignment, not a block. An arrow requires
both operands.

The document parser does not define a universal meaning for `<-`, evaluate its
right side, or define `in` bindings. An application consuming this tree
chooses and validates its own semantics; Rune-Web interprets a postfix arrow
on a brace element as a loop, as described below. The separate `.vect` script
parser interprets `answer <- stdio` as an input command; the example above is
only an ordered document declaration and does not read standard input.
This ordered representation supplements the legacy section maps and series;
it does not change those maps into ordered or duplicate-preserving structures.
Standalone names and simple named text declarations, such as `p "Hello"`,
are also retained as source text for an application to interpret. They may be
accepted even when the legacy section map has no corresponding value; consumers
must validate declarations they use. Other unrecognized lines remain errors.
Source: `src/source_syntax.rs`, `src/rune_ast.rs`.

## Verify JSON against a schema

Native Rune execution supports `verify source as Schema into target`. It parses
a JSON string from a dotted context path and validates the resulting object
before assigning it to a simple target. For example:

```rune
@Schema/Order
id = number
skus = [Sku]

@Schema/Sku
id = number
price = number

@Route/POST /orders
expect = Order
run:
    verify body as Order into order
    respond 200 order
```

Run `vectrune examples/api/verify_order.rune` for the full example. All
declared fields are required; additional fields are allowed. Types are
`string`, `number`, `bool`, another named schema, or an array of one of
those types, such as `[Sku]` or `[string]`. Nested validation is limited to
64 levels. Invalid JSON or a value that does not match produces HTTP 400;
an unknown/invalid schema, malformed command, missing or non-string source,
or read-only target is an execution error (HTTP 500 in REST). The target and
`___last_exec_result___` are unchanged on failure; on success only the target
is written, including if the target is `___last_exec_result___`. The raw body
is preserved unless it is explicitly the target.
OpenAPI describes array fields and includes the possible 400 response.
This command is distinct from legacy `validate`, which only checks scalar
fields. Experimental background jobs also support this form; schema definitions
and targets are preflighted before the job starts, while invalid data fails the
job at runtime rather than producing an HTTP response.

Frontend-oriented documents may also use `@Page`, `@Component`, `@Style`, and `@Logic` sections when `@Frontend type = rune-web` is configured. This is currently treated as a frontend mode layered onto app routing, not as a separate `@App type`.

## Standalone logic actions

Actions may be declared inside `@Logic` as before, or in a separate section
targeting an existing `@Logic`. Both forms produce the same action and can
coexist in a document:

```rune
@Logic/counter
state:
    count = 0
action reset:
    count = 0

@Action/add
logic = counter
params = [a, b]
run:
    count += a + b

@Action/counter/increment
run:
    count += 1
```

In `@Action/name`, `logic` is required. `@Action/logic/name` encodes the
target in the path; `logic` is optional there and must match if supplied.
Names and parameters are ASCII identifiers. `params` is optional and accepts
a list of names, quoted or unquoted; `run:` is required. Actions from imports
attach to the same target as local actions. A missing target, duplicate action
(including an inline action with the same name), invalid parameters, or unknown
field is an error. Reuse an action name in different logic sections with
distinct targets.

Rune-Web, Pixel, Pixel-3D, Sprite2D, ASCII Animator, and logic tests use the
same normalized action definition. This syntax targets `@Logic`, not `@Module`
or `@Type`. The API emulator does not execute frontend actions. See the
runnable `examples/beginner/action_sections.rune` and its logic test.

## Named Rune-Web views

A page can attach a named view instead of declaring its own `view:` block:

```rune
@Page/home
view = greeting
state:
    name = "Rune"

@View/greeting
main:
    h1 "Hello {name}"
```

Multiple pages may attach the same `@View`; it uses each page's state, logic,
bindings and component references. A view contains a tree directly in its
section or in an explicit `view:` block; don't mix the two forms. It has no
props; use `@Component` for reusable elements with props. A page cannot use
both `view = ...` and `view:`. Missing or duplicate named views are errors.
See [idiomatic HTML examples](../../examples/rune-web/view/README.md).
Source: `src/apps/rune_web/parser.rs`.

## Brace trees and HTML paths

Rune-Web also accepts a brace tree in `@View`, or a `view { ... }` block in
`@Page` or `@Component`. Existing indented trees remain supported:

```rune
@View/cards
main {
    h1 { text = "Cards" }
    Card {
        text = it.text
    } <- cards
}

@Component/Card
props: [text]
view {
    p { text = text }
}
```

Brace element headers can also use the existing Rune-Web attribute syntax, for
example `main class="cards" { ... }` or `p data-id={item.id} { ... }`.
Write header attributes without spaces around `=`; properties inside the
block use `name = value`.

In brace properties, quoted strings are literals with `{...}` interpolation;
unquoted values are expressions. Component properties pass through the same
rules. `<- cards` binds `it`; `<- card in cards` uses an explicit binding.
`style = {color: "red", font-size: "2rem"}` accepts an inline property map.
Properties end at a newline or the enclosing `}`. A brace view currently has
one root tree (or an explicit `view { ... }` wrapper), and brace syntax is not
mixed into an indented `view:` block.

HTML paths declare a tree across sections and can be inserted in either view
style:

```rune
@View/home
view:
    main:
        Html/example

@Html<section>/example
@Html<p>/example/greeting
text = "Hello <strong>{name}</strong>"
@Html<li>/example/card <- cards
text = it.text
```

Paths identify nodes, not routes. Parent nodes must exist; paths are unique.
`Html/example` inserts a subtree, and an unambiguous root name such as `example`
is shorthand. On a collision, use `Html/name`, `Component/name`, or `Tag/name`.
HTML tags and custom element names are allowed. `@Html#text/path` declares an
escaped text node. A node's `text` precedes its children. Siblings default to
one-based declaration order; `order = 3` overrides that value, with ties
resolved by declaration order.

Properties use the same quoted-literal/bare-expression rule. Nodes support
`each = card in cards` (or `<- card in cards` on the header), `if = card.visible`,
and Rune-Web events such as `click = select(card.id)`. The condition is evaluated
inside the loop. `attrs = {"data-id": card.id}` supplies explicit attributes;
maps must be on one line. Literal inline markup in `text` supports balanced
`a`, `b`, `em`, `strong`, `i`, `span`, `code`, `small`, and `abbr` elements;
interpolation in markup attributes is rejected. Dynamic text is escaped, not
treated as HTML. More complex markup should use child `@Html` nodes.
Source: `src/rune_parser.rs`, `src/apps/rune_web/parser.rs`.

## Backend object mappers

Named `@Mapper` sections construct JSON objects without mutating their inputs.
They run in standard native backend step assignments; they are not implemented
in background jobs, Rune-Web, or the emulator. They have access only to
`source` (or its shorthand `src`), an explicitly supplied `context` (or `ctx`),
and declared `@Values` constants through `values`. They cannot directly access
request variables, process environment values, or I/O.

```rune
@Schema/Tax
name = string
amount = number

@Mapper/Defaults
name:
    when src.region == "US": "STATE"
    when src.region == "CA": "BRTAX"
    else: "VAT"

@Mapper/Tax
config {
    output = Tax
}
name:
    when source.type ?? "" in ["VAT", "GST", "STATE"]: source.type
    else: ctx.name
amount = src.amount

@Mapper/Order
taxes.items = map each Tax source.taxes with ctx

@Route/POST /orders
run:
    request = parse-json body
    defaults = map Defaults request
    result = map Order request with defaults
    respond 200 result
```

An optional `input = Schema` or `output = Schema` inside a `config` block applies the same required
field, type, and nesting rules as `verify`. Schema failures are execution
errors, not HTTP 400 responses. Fields may be JSON literals, dotted `source` or
`context` paths, `??` fallbacks, or `map Mapper source.path [with context.path]`
and `map each Mapper source.array [with context.path]`. `??` treats a missing
path, null, and an empty string as absent. Mapped output paths can be dotted but
cannot overlap. `input`, `output`, and `config` remain available as output
field names when used as field assignments.
`src` is interchangeable with `source`, and `ctx` with `context`, in mapper
expressions, conditions, and nested map inputs or context arguments. Outside a
mapper, `src` and `ctx` are ordinary context variable names, not aliases.

Mapper expressions may reference constants from any `@Values` or
`@Values/<namespace>` section, including imported sections:

```rune
@Values/tax
taxTypes = ["GST", "VAT"]

@Mapper/Tax
name:
    when src.type in values.taxTypes: src.type
    else: "other"
```

`values.taxTypes` works when the name is unique across all value sections.
For duplicate names, qualify them as `values.tax.taxTypes`; use
`values.root.taxTypes` for an unnamed `@Values` section. `root` is reserved
and cannot be used as a named `@Values` namespace in mapper lookups. A
qualified namespace takes precedence over an unqualified object with the same
name. Missing paths fail unless an explicit fallback is supplied; ambiguity
is always an error, even with a fallback. Mapper lookups read the document's
declared values, not variables named `values` from the request context. As with
other `@Values`, `$NAME$` may be resolved from the environment during document
loading; do not put secrets in values that mappings may return.

`optional source.path` returns null for a missing path but preserves null and
empty strings already present. `to-string` converts a value as the native
`to-string` builtin does, but a missing path is an error unless made optional.
String expressions can be joined with `+`; both operands must be strings. For
example, `id = source.name + "_" + to-string source.number`. The fallback
operator `??` has lower precedence than `+`, and `to-string` and `optional`
apply to the operand to their right.

Conditional fields use ordered `when` branches and a required final `else`;
the first matching branch wins. Conditions support boolean values, `==`, `!=`,
and `in` with an array, using JSON value equality. Branch results use the same
field expressions. JSON strings require double quotes. This is a deliberately
limited expression grammar, not arbitrary Rune expressions or builtins.

Nested mappers receive no context unless `with` explicitly supplies one.
`map each` requires an array and preserves its order. Missing paths without an
explicit fallback, invalid definitions, schema mismatches, recursion, and
resource limits fail the whole assignment without writing partial output.
Mapper nesting is limited to 64 and each top-level invocation has a budget of
100,000 mapped objects. `vectrune check` preflights mapper definitions,
inheritance and nested mapper references, cycles, conflicting output paths,
schema definitions, declared value references, and backend map calls without
executing mappings. It cannot determine runtime source/context contents, so
missing data, dynamic types and output schema mismatches still fail at runtime.
Missing values guarded by `optional` or `??` are allowed; ambiguous values are
always reported.

### Composing mappers

Use a parenthesized header to inherit fields, combining parents with `&`:

```rune
@Mapper/Address
city = src.City
phone = src.Phone

@Mapper/Location
country = src.Country

@Mapper/ShippingAddress(Address & Location)
phone = src.Phone ?? ""
```

The equivalent longhand puts `extends = Address & Location` inside a
multiline `config { ... }` block on `@Mapper/ShippingAddress`. A header and
config cannot both specify parents. Inherited fields evaluate against the same
source and explicitly passed context as the child. Child fields replace
identically named inherited fields before evaluation, so overridden expressions
are not evaluated. Conflicts between different parents require the child to
override the exact field; overlapping dotted paths remain errors. A common
ancestor inherited through multiple parents is included once.

All inherited and child `config` input schemas validate the original source;
all output schemas validate the final merged object. Unknown parents, cycles,
invalid config and unresolved conflicts fail the mapping without assigning
partial output. `input`, `output`, and `extends` must be declared inside
`config`, not as standalone assignments; standalone assignments create output
fields. The JSON representation stores this separate metadata under
`$mapper_config`.

## REST not-found responses

REST apps serve a Vectrune 404 page when an unmatched request explicitly accepts
`text/html` with a positive quality value. Missing `Accept`, wildcards alone,
JSON requests and `text/html;q=0` retain the empty 404 response. The page lists
declared REST route methods and path templates, **including authenticated routes**;
it does not list every mounted or generated endpoint. To avoid exposing those
templates, set `not_found_page = false` in `@App`.
Concrete GET paths using safe URL characters are links; parameterized paths,
other methods and paths that cannot be linked safely remain text.

An optional `@NotFound` section overrides the default even when disabled and
executes for unmatched requests regardless of `Accept`:

```rune
@NotFound
content_type = text/html; charset=utf-8
run:
    respond 404 "<h1>Not found</h1>"
```

`run:` uses normal native REST execution: set an explicit status with `respond`;
without it the usual 200 result applies. `content_type` is optional and otherwise
the response is text/plain. The raw request body is available as `body`, subject
to Axum's default string-body limit; path parameters are not available because
no route matched. See `examples/beginner/not_found.rune`.

Matched routes (including their own 404s), method mismatches, `/assets`, and
non-root static mounts retain their existing handling. A root static frontend
serves existing files first and applies the fallback to missing GET/HEAD files;
other static methods retain the static service's 405 behavior. Rune-Web routes
continue to take precedence. Source: `src/apps/rest/mod.rs`.

## Pretty-print REST JSON

Append `?pretty=1` to a REST route URL to indent a response that is valid JSON:

```sh
vectrune teaching_website/content/docs/app.rune
curl 'http://127.0.0.1:3000/greetings/Ada?pretty=1'
```

The presence of the case-sensitive `pretty` parameter enables formatting:
`?pretty`, `?pretty=`, and `?pretty=0` also enable it. Other query parameters
can be combined with it. REST route responses, generated CRUD handlers,
`/openapi.json`, and `@NotFound` responses with the default text/plain, JSON
or `+json` content type support it. Valid JSON
is detected from the response body even when its content type is `text/plain`;
non-JSON bodies, explicit non-JSON `@NotFound` content types, static files and
frontend responses are unchanged. Status codes and content types do not change.
Without `pretty`, output is unchanged. Query parameters are otherwise not made
available to native REST `run:` steps. Source: `src/apps/rest/mod.rs`.

Source builds support [namespaced logic modules and composable entity types](logic-modules.md)
in the shared Rune-Web runtime, including ordinary pages and Pixel game hosts.
Use `modules = {"wallet":"Wallet"}` and `types = ["Pet"]` in `@Logic`.
Module actions/helpers are exported explicitly; type constructors run in actions
and return plain-data records with stable IDs. Existing flat logic stays compatible.

## Rune-Web components

Rune-Web supports reusable view sections through `@Component/<name>`.

```rune
@Component/HeroBanner
view:
    section .hero:
        h1 "Learn Vectrune"

@Page/home
view:
    main:
        HeroBanner
```

Current component behavior:
- component references are expanded during frontend parsing, before server rendering and browser runtime generation
- referencing a component in `view:` uses the component name as a tag-like node, such as `HeroBanner`
- component invocations inherit page state and loop locals automatically
- props (named string values) can be passed at the invocation site as key-value pairs: `HeroBanner title="Learn Vectrune"`

### Component props

Props give each component invocation its own values without touching shared app state.
Inside the component `view:`, reference props with the standard `{propName}` interpolation syntax.

```rune
@Component/Greeting
view:
    div .greeting:
        h2 "{name}"
        p "Welcome to {place}"

@Page/home
view:
    main:
        Greeting name="Vectrune" place="the teaching site"
```

- Props are **static strings** evaluated at invocation time.
- Props can reference loop locals or state using `{…}` syntax at the invocation site (e.g., `title="{item.name}"`).
- Multiple props are space-separated on a single invocation line.
- Component definitions remain reusable — the same `@Component` can be invoked with different props in different places.
- Classes, ids, inline text, events, and child content on the invocation line are not supported; use props instead.
- When passing loop locals, props, or state into view text/attrs, use interpolation braces such as `TicketCard ticket={ticket}`, `id="{id}"`, or `h2 "{title}"`.

#### Declaring expected props with `props:`

A component can declare the props it expects using a bracket-list at the top of the section:

```rune
@Component/Card
props: [title, subtitle?]
view:
    div .card:
        h2 "{title}"
        p "{subtitle}"
```

Behavior:
- Props listed **without** `?` are **required**. If a caller omits one, the parser errors with the missing prop name.
- Props listed **with** a trailing `?` are **optional**. Callers may omit them without error.
- If no `props:` line is declared, no validation is performed — any invocation is accepted.

```rune
# props: [message, level?]
# "message" is required, "level" is optional

@Component/Alert
props: [message, level?]
view:
    div .alert:
        p "{message}"

@Page/home
view:
    main:
        Alert message="Something went wrong"    # ok — level is optional
        Alert                                   # error — message is required
```

## Rune-Web loops

Rune-Web currently supports two equivalent loop styles inside `view:` blocks.

### Inline loop form

This is the existing compact form used in the Tic Tac Toe example:

```rune
button .cell data-index="{index}" click=play(index) "{cell}" <- (cell, index) in board
TicketCard ticket={ticket} <- ticket in board.backlog
```

### Block `for` form

Rune-Web now also supports a block form that is often easier to read for nested component trees:

```rune
for ticket in board.backlog:
    TicketCard ticket={ticket}

for ticket, index in board.backlog:
    div .row data-index="{index}":
        TicketCard ticket={ticket}
```

Current behavior:
- `for` is treated as a protected control keyword inside Rune-Web `view:` blocks
- `for item in collection:` binds the current array item to `item`
- `for item, index in collection:` binds the current array item to `item` and the zero-based array index to `index`
- the block `for` form compiles to the same loop AST/runtime behavior as the inline `<- ... in ...` form
- loop collections are currently array-oriented in server rendering and browser runtime generation

### Backend `run:` loops

Backend `run:` blocks support the same item and optional zero-based index
syntax:

```rune
result = []
for line, index in order.lines:
    mapped = { sku: line.sku, position: index }
    append result mapped
```

Bindings are scoped to each iteration; initialize an accumulator before the
loop to retain changes. Nested loops and responses from within loops are
supported. A binding cannot shadow an `@Values` name. Unlike Rune-Web's action
runtime, a missing or non-array collection fails the backend operation instead
of silently skipping it. Each execution is limited to 100,000 iterations across
all nested loops. The collection is evaluated once when the loop starts.
These blocks use the shared backend step interpreter; experimental strict
background jobs do not support nested blocks.

For field projection without a loop, `ids = list.map orderLines "Item.ItemID"`
returns a new array in input order. The second argument is a dot-separated
string of object keys; array indices and expressions are not supported. An
empty input produces an empty array, and existing null values are preserved.
Non-arrays, invalid paths, and missing fields fail the operation without
assigning a partial result. `list.map` is available in native execution,
Rune-Web, and Rune-Emulator.

## Rune-Web localization

Define translations in `@I18N/<locale>` sections with matching groups and keys:

```rune
@I18N/en_us
Common {
    hello = "Hello"
}

@I18N/es
Common {
    hello = "Hola"
}
```

Use `%i18n.Common.hello%` in view text or attributes, or `{i18n.Common.hello}` in expressions and component props. `locale = en_us` on `@Frontend` selects the default bundle. The native server accepts `?locale=es` to select another defined bundle for a request. Missing keys do not fall back to another bundle.

An optional `locale_paths` map on `@Frontend` mounts explicit locale URLs:

```rune
locale_paths = { "es": "/es/", "fr": "/fr/" }
```

Each map key must name a defined `@I18N` bundle. Paths are mounted on the native server and can be exported with `vectrune site.rune --path /es/ -o html`. Static hosting requires a generated HTML file at each locale path; it does not evaluate locale query parameters.

## Import declarations

Rune files may declare top-level imports before sections and other top-level content:

```rune
#!RUNE
import "parts"
import "shared_logic.rune"

@App
name = Multi File App
type = REST
```

Current import behavior:
- `import "file.rune"` loads another Rune file before parsing the current file
- `import "directory"` loads all `.rune` files directly inside that directory in sorted filename order
- imports are resolved relative to the importing file's directory
- imported sections are merged first, then the current file is merged on top
- later local key-value assignments override imported key-value assignments when section paths match

The native loader also supports locked Git dependencies via
`import "pkg:widgets/widgets.rune"`. Package names identify sources, not Rune
section namespaces; distinct installed package instances defining the same
section cause an error, while local overrides retain normal merge behavior. See
[Git dependencies](../runtime/cli.md#git-dependencies-experimental)
for setup and current limitations.

Import declarations are handled by a pre-parse loading step. They are not normal runtime statements.

Section key-value pairs may also use inline object literals, including empty objects.

```rune
@Config
state = {}
player = { "name": "worm", "score": 0 }
```

## Common value shapes

The runtime and parser support these common value categories:
- strings
- numbers
- booleans
- lists
- maps/objects

Inline objects and lists are used in runtime expressions as well as data definitions.
For section key-value assignments, JSON-style object literals such as `player = { "x": 10 }` are parsed into map/object values rather than kept as raw strings.

## Portable object syntax

Extended `.vect` scripts, backend `.rune` `run:` blocks, Rune-Web actions and the
browser emulator share these construction and lookup forms. Construction and
reads also work in Rune-Web initial `@Logic` state; mutations belong in executable
scripts, `run:` blocks or actions.

```rune
local batch = { id: i + 1, x: 10, stats: { hp: 3 } } * 3 inc x by 5
actors = [batch with { y: 20 }, batch with { y: 40 }] all { alive: true }
id = 2
actors[]id.stats.hp -= 1
selected = actors[]id
result = { actors, selected }
```

- `{ name, score }` means `{ name: name, score: score }`; explicit and shorthand
  fields can be mixed and nested.
- `{ template } * COUNT inc (x, start_x) by STEP with { overrides }` creates a
  batch. `inc x` is accepted for one property. The template and overrides may use
  zero-based `i`; increments apply before overrides. Counts are integers from 0
  through 1,000,000 and steps are finite numbers.
- `grid COLS x ROWS at (X, Y) step (DX, DY) with { overrides }` emits rows in
  order with position, start position, column and row fields. Overrides may use
  `i`, `row`/`r` and `col`/`c`. `from` is an alias for `at`.
- `with { ... }` copies an object or overrides every object in an array;
  `all { ... }` uses the same operation. Generated and overlaid batches expand
  inside arrays; ordinary nested arrays stay nested. Copies have independent
  nested data, so updates leave the template and other copies intact.
- A named overlay such as `alien with { y: 40 }` uses `alien` when that binding
  exists. Otherwise it looks for `alien_batch`. This shorthand applies to
  overlays in every host, including Rune-Web initial state.
- `objects[]id` selects the first object matching the current `id` binding;
  numeric and string IDs compare by their string value. It supports reads,
  replacements, nested writes and compound writes, including
  `orders[]id.items[]sku.qty += 1`. Missing-match writes do nothing; use `??`
  for a missing read's fallback. For example, `item = items[]id ?? null`
  passes `vectrune check --deny-warnings`. See the
  [lookup fallback example](../../examples/language/matching_lookup_fallback.rune).
- `local` and `let` create bindings in the current execution scope. Rune-Web
  initial-state locals are private templates and are omitted from public state.

Backend construction fields support literals, paths, arithmetic, comparisons,
booleans, nullish fallback and ternaries. Helper calls and other statements retain
their host-specific support. Bare variable assignment retains each host's
existing value/reference behavior.

The searchable library and `man vectrune-language` document these forms under
**object property shorthand**, **object replication**, **object grid**, **local
templates**, **object overlays**, **matching object lookup** and **compound
assignment**, all sourced from `knowledge/reference/library.json`.
The shared examples are verified by `tests/conformance/objects.json`,
`tests/conformance/object_programs.json` and `tests/object_syntax_parity.rs`.
Runnable script, API and interactive web examples are in
[`examples/language/objects/`](../../examples/language/objects/README.md).

## Execution model

`run:` blocks are executed step-by-step.
A step may be:
- an assignment like `user = users.find it.id == id`
- a builtin call like `parse-json`
- a response command like `respond 200 user`
- a conditional block using `if ...`

Native `find` and `find-index` compare two strings by exact text. For example,
`items.find it.id == "1.10"` selects the string ID `"1.10"`. Comparisons
between a number and a numeric string still use the numeric value, as when
a URL parameter is used to look up a numeric ID. See the
[string ID example](../../examples/language/find_string_ids.rune).

In native backend execution, a `func` invocation propagates builtin errors
from its steps to its caller, stopping the surrounding `run:` block. For
example, `func read_config load-rune missing.rune` followed by `read_config`
fails the enclosing run if the file cannot be loaded. A function's explicit
`respond` remains its result value rather than ending the caller's run; this
is distinct from a builtin error. Do not treat HTTP-style responses as a
general message acknowledgement or delivery guarantee.

When a native arithmetic operand invokes a builtin, separate the arithmetic
operator with whitespace: `next_id = books.max it.id + 1`. An error, explicit
response, or non-numeric result from that operand stops the enclosing run
rather than being ignored or invoking the command again as a fallback.
Operators inside quoted arguments and unspaced path or URL components are not
treated as separators for command operands. Numeric expressions still support
operators without spaces.

## Context and path lookup

Runtime steps resolve identifiers from execution context.
Common values include:
- direct variables such as `id`
- nested values such as `body.name`
- request path params under `path.params.id`
- bracket-path lookups such as `state.players.[id].score`

Bracket lookups are important when part of the path comes from another variable.

## Request body behavior

When a request body is present, it initially enters context as `body`.
Before parsing, `body` may be a raw string.
After `parse-json`, `body` can become a structured JSON object.

Use `present = is-set body.response` to check whether the client supplied a
field. A negative number, zero, or explicit `null` still counts as present.
See the [response presence example](../../examples/language/presence_check.rune).

## Shared memory keys

In native Rune, `memory.set key record`, `memory.get key`, `memory.del key`,
`memory.push key item`, and `memory.cas key expected next` use the literal key
`key`. Quoted keys also identify literal entries. To choose a key from the
current context, add `--key-from-context` after the positional arguments.

```rune
memory.set path.params.id record --key-from-context --ttl 300
stored = memory.get path.params.id --key-from-context
items = memory.push path.params.id item --key-from-context
swapped = memory.cas path.params.id expected next --key-from-context
memory.del path.params.id --key-from-context
```

The key path must resolve to a nonempty string. An invalid path, unknown flag,
or extra argument stops the operation with a builtin error. For a context key,
supply the value argument explicitly when writing. Use `memory.push` for atomic
list appends or `memory.cas` for atomic compare-and-set under concurrent
requests, and pass `--ttl <seconds>` on writes to expire per-user records
automatically. Shared memory is process-local.
Run `vectrune test examples/data/memory/learner_records.test.rune` to try two
independent learner records.

## Placeholder expansion in strings

An unquoted Rune object expression after an explicit status becomes JSON
text. For example, `respond 202 { queued: true, queueId: id }` looks up `id`
in the current context and returns the resulting object.

Native `log` and `respond` expand `{path}` placeholders in message text using
the current execution context. For `respond`, `{pretty path}` inserts an
indented JSON representation of that value; `{path}` inserts strings without
quotes and other values as compact JSON. This is separate from the `?pretty`
query parameter, which formats a complete JSON response. A prefixed response
like `Echoed: ...` is text, not JSON.

```rune
@Route/POST /echo
run:
    data = parse-json
    respond 200 "Echoed: {pretty data}"
```

See `examples/beginner/app.rune`. Unknown placeholders remain unchanged.
Escape literal braces as `\{` and `\}` in `respond` text; inserted values are
not interpolated again. Direct variable responses such as `respond 200 data`
retain their existing serialization and are not interpolated. The browser API
emulator supports message interpolation; its response bodies remain emulator
values rather than native HTTP strings.

Example:

```rune
@Route/GET /users/{id}
run:
    log "Fetching user with ID: {id}"
    respond 200 id
```

Nested expressions are also useful:

```rune
log "Player {id} score={state.players.[id].score}"
```

## Conditional blocks

Conditional `if` blocks are supported with arbitrary nesting depth. Indentation determines scope:

```rune
if condition1:
    statement1
    if condition2:
        statement2
        if condition3:
            statement3
```

All statements within an indented block are executed when their `if` condition is true.
Nested conditionals can go as deep as needed; proper indentation is critical for parsing.

### Multiline `@Logic` expressions

Inside `@Logic` series and `@Action` bodies, assignments and `if` conditions may continue on lines
indented further than the first line. `=`, ternary `?` and `:`, and boolean
`||` and `&&` may end a line; ternary and boolean operators may also begin the
next line:

```rune
@Logic/demo
state:
    score =
        0
    label = "normal"
action update:
    label = score > 10
        ? "high"
        : "normal"
    if score == 2 ||
        score == 4:
        label = "bonus"
```

The `if` header ends at its block colon; the body remains indented beneath the
original `if`. Do not put blank lines or comments between continued parts.
Existing balanced object, array, and call continuations remain supported. This
operator-continuation syntax is specific to frontend logic; the separate API emulator
does not parse or execute `@Logic` actions.

Use `vectrune check path/to/file.rune --json` for load diagnostics, including
the file and starting line of an incomplete continuation, and
`vectrune path/to/file.rune -o json` to inspect the parsed document structure.
The latter shows the document parse, not a trace of execution.
Implementation: [`src/rune_parser.rs`](../../src/rune_parser.rs);
examples and execution coverage: [`tests/logic_continuation.rs`](../../tests/logic_continuation.rs).

## Conditional chains (`if` / `else if` / `elif` / `else`)

Conditional branching supports chained `else if` (or `elif`) and `else` blocks across native `run:` blocks, Rune-Web actions and views, and `.vect` scripts:

```rune
if score >= 90:
    grade = "A"
else if score >= 75:
    grade = "B"
elif score >= 60:
    grade = "C"
else:
    grade = "F"
```

- Supported in native `run:` steps (`src/core/mod.rs`), Rune-Web `@Logic` actions/`func` helpers and `@Page`/`@Component` views (`src/apps/rune_web/parser.rs`, `runtime/rune-web/src/statement.ts`, `rendering.ts`), and `.vect` scripts (`src/cli/vect.rs`).

## Pattern matching and switch blocks

Pattern matching with `match` (or `switch`) evaluates an expression once and executes only the first matching case branch without evaluating remaining branches:

```rune
match status:
    "title":
        statement1
    "select":
        statement2
    "playing", "player_dying":
        statement3
    else:
        fallback_statement
```

- Supports literals (strings, numbers, booleans) and context identifiers.
- Comma-separated patterns (e.g. `"easy", "normal":`) match if any pattern matches.
- Wildcards `else:`, `default:`, `_:` handle unmatched fallbacks.
- Supported in native REST / Route `run:` blocks, `.vect` scripts, and Rune-Web / Pixel-3D actions and `func` helpers.

## Compound assignments, spread syntax, and Rune introspection

- **Compound assignments** (`+=`, `-=`, `*=`, `/=`, `%=`) update variables and nested paths in place across native `run:` blocks, Rune-Web actions/`func` helpers, and `.vect` scripts. On strings, `+=` concatenates.
- **Array append**: `items.push(value)` appends to an array in native `run:`, Rune-Web, and `.vect`.
- **Object and array spread** (`{ ...base, color: "c" }`, `[0, ...items, 4]`) work in the shared expression engine (`runtime/rune-web/src/core_expression.ts`) across Rune-Web and `.vect`, alongside Rune's `with` overlay operator.
- **Multi-statement `func` helpers** in `@Logic` and `@Module` support `local`, `if` / `else if` / `else`, `for`, `match`, and direct `return { ... }` object literals.
- **`rune.parse` and `rune.format`**:
  - `rune.parse(source)` parses Rune source text into `{ sections: [{ kind, name, path, kv, series }] }` in native `run:`, Rune-Web, and `.vect`.
  - `rune.format(source, line_width?)` conservatively formats Rune source to match `vectrune fmt` (default width `100`, minimum `20`) in native `run:`, Rune-Web, and `.vect`.

## Arithmetic and comparisons

Vectrune supports arithmetic-style expressions and equality checks in runtime evaluation.
Examples in the current codebase include:
- `j = 1 + 1`
- `new_id = books.max it.id + 1`
- `if state.players.[id].x == state.food.x`

Comparison operators like `>`, `<`, `==`, `!=` work in conditional expressions and do not conflict with multiline key markers.

### Relaxed `==` and exact `===`

`==` is relaxed. It can treat text and numbers as equal, and some paths convert more than others.
`===` and `!==` are exact and give the same answer everywhere: same type and same value, with no conversion.

| Comparison | Result |
|---|---|
| `"7" === 7` | false |
| `"1.10" === "1.1"` | false |
| `3 === 3.0` | true: numbers compare by value |
| `[1, 2] === [1, 2]` | true: lists and objects compare by content |
| `{ a: 1, b: 2 } === { b: 2, a: 1 }` | true: key order does not matter |

A missing value counts as `null`. Use `===` for ids and typed answers. See the
[strict equality example](../../examples/language/strict_equality.rune).

`tests/conformance/comparisons.json` records what `==` returns on each path, so it only changes on purpose.

Native `if` conditions evaluate numeric arithmetic on either side of a
comparison. Use parentheses to group operations. For example,
`if correct * 100 >= pass_percent * total:` compares the computed values.
An arithmetic operand that fails to produce a number leaves the comparison
false. See the [arithmetic comparisons example](../../examples/language/arithmetic_comparisons.rune).

## @Values

A top-level `@Values` section declares read-only constants for server-side `run:` blocks.
Names resolve like any context variable; request data cannot shadow them, and reassigning one fails with a 500.
`@Values` is not implemented in Rune-Web. See `runtime/fetch.md`.

Use an unquoted JSON array such as `points = [1, 2]` to declare a list.
Arrays can span multiple lines and contain nested arrays and objects.
Use `points_text = "[1, 2]"` when you want a string. See the
[list constants example](../../examples/language/values_arrays.rune).

```rune
@Values
weather_url = "https://api.open-meteo.com/v1/forecast?latitude=49.28&longitude=-123.12&current=temperature_2m"

@Route/GET /weather
run:
    weather = fetch-json weather_url
    respond 200 weather
```

## Environment variables

String values may reference environment variables using `$NAME$` syntax.
This is primarily documented as a value-substitution feature for configuration-like values.
An unset variable currently substitutes an empty string.

The native CLI can load a dotenv file before parsing the app:

```sh
vectrune --env-file dev.env app.rune
vectrune --env prod app.rune
```

Declare named profiles in the entry document or an imported Rune document:

```rune
@Environment
dev = dev.env
prod = prod.env
default = dev

@Environment/dev
FEATURE_ENABLED = false
```

The selected profile's file is relative to the file containing `@Environment`;
an explicit `--env-file` path is relative to the working directory. Without a
flag, the `default` profile is loaded. `--env` selects another declared
profile. `--env-file` ignores the profile declaration and inline settings,
even when `--env` is also present. Files are required when selected. The
optional `@Environment/<profile>` section contributes string, number, and
boolean environment values; the selected dotenv file overrides these entries,
and both override the inherited process environment. The process environment
is changed only in the Vectrune process and its children.

Dotenv supports comments, `export`, single and double quotes, and variable
interpolation according to `dotenvy`. Quote values containing `$` with single
quotes when they should remain literal. Errors fail startup without displaying
the file contents. Loading is opt-in via a flag or an app's `@Environment`
declaration, and does not discover `.env` files automatically. Profiles require
a single Rune entry point; they are loaded at process startup, so restart after
changing an environment file. `--env-file` also works with developer commands,
including `vectrune test --env-file dev.env ...`.

Do not commit credentials or put them in inline profile sections. Exclude local
dotenv files from version control, and be aware that substituted values can
appear in output, diagnostics, exported documents, or generated artifacts.
The [environment example](../../examples/language/environment/app.rune) uses
public demonstration values only.

## Authoring guidance

When documenting or teaching new language behavior:
- prefer tested examples
- call out whether behavior is parser-level, runtime-level, or builtin-level
- distinguish clearly between raw strings and parsed JSON/object context
- note whether a feature is generally available or only supported by a specific builtin
