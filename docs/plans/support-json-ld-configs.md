# Load JSON-LD config files

**Status:** Based on `d43c5720` · Implementing since `d7e12246` · 5 of 5 steps done

## Goal

`ConfigLoader` can load `.jsonld` files alongside `.json`. A document's `@context` is used to work
out which setting each key refers to, so aliased, prefixed, and full IRI keys all reach the right
setting. Everything else in the document is read as plain JSON.

This is deliberately a basic subset of JSON-LD, not a conforming processor.

**Out of scope:**

- **Expansion and compaction.** Considered and set aside, see "Resolve keys only" below.
- **Fetching remote contexts.** The app registers the ones it wants to support.
- **Rendering JSON-LD**, or allowing `@context` in generated JSON Schemas and templates. This is
  about loading only.

## Current state

- A source is read, then handed to the first registered format whose `should_parse` accepts it
  (`crates/schematic/src/config/loader.rs:555`). Formats implement `SourceFormat<T>` for any
  `T: DeserializeOwned` (`crates/schematic/src/config/source.rs:150`), so they see the source and
  its text, but no setting names, schema, HTTP client, or cache.
- `ConfigLoader::new` registers a format per enabled feature (`loader.rs:111`), and `add_format`
  appends one (`loader.rs:135`). Nothing accepts `jsonld`, so it fails with `NoMatchingFormat`,
  whose help text comes from `ConfigError::no_matching_format`
  (`crates/schematic/src/config/error.rs:192`).
- `JsonFormat` (`crates/schematic/src/config/formats/json.rs`) strips comments and trailing commas,
  treats blank content as `{}`, then deserializes the text straight into the partial. It accepts
  `json` and `jsonc`.
- `YamlFormat` (`formats/yaml.rs`) is the precedent for going through a `Value` first. The second
  pass has no location, and an error it can't locate keeps `span: None`, which
  `tests/errors_test.rs` asserts (`leaves_an_error_from_a_merge_key_unlocated`).
- The loader adds the location and `set_help` text to `ConfigError::Parser` only (`loader.rs:569`),
  so errors should be a `ParserError` (`crates/schematic/src/config/parser.rs`).
- Partials deny unknown fields by default, so a key that matches no setting is already an error. The
  exceptions are `allow_unknown_fields` and a flattened map.
- `#[setting(rename = "@id")]` already works with JSON.

There are no specs in `docs/specs`.

## Decisions

- **Resolve keys only**: each key is resolved to an IRI using the context, then renamed to the
  setting with that IRI. Values stay as written. Full expansion and compaction was rejected because
  it loses information that configs depend on: `"a"` and `["a"]` expand to the same thing, nested
  arrays are flattened, and nulls are dropped. The established crate for it, `json-ld`, also needs
  Rust 1.96 as of 0.22, where `schematic` declares 1.90, and the older 0.21 is superseded.
- **One vocabulary IRI**: the app passes a base IRI, and a setting's IRI is that base followed by
  its serde name, at every nesting level. Matching is therefore only string concatenation and prefix
  stripping, with no setting names needed. Per-setting IRIs were rejected, as they need derive
  changes.
- **The format is registered by the app**, not by `ConfigLoader::new`, which can't know the IRI.
- **Preloaded contexts only**: a context URL must have been registered with the format. Any other is
  an error, and loading never uses the network.
- **`@id` and `@type` pass through** like any other key, so a config that doesn't declare them
  reports an unknown field. Their values aren't resolved.
- **A key that belongs to another vocabulary keeps its full IRI**, rather than the name as written.
  With `"@vocab": "https://schema.org/"`, `name` becomes `https://schema.org/name`. It must not
  reach the app's `name` setting, and the unknown field error then says why. Where a config accepts
  unknown fields, the key is treated like any other unknown one: a flattened map keeps it under its
  IRI, and `allow_unknown_fields` ignores it.
- **Unsupported JSON-LD features are errors**, following the project's preference for loud failure.
  The exception is a term's `@type`, `@set`, and `@list`, which are accepted without effect, as
  they're common and only describe a value that is already written as the config expects.
- **`@vocab` can't use a prefix that the same object defines.** This is stricter than the
  specification, which reads `cfg:` as an absolute IRI there, as the prefix isn't defined yet. Every
  key would then get a wrong IRI, which `allow_unknown_fields` would hide.
- **Part of the `json` feature**, as it adds no dependency. _(Assumption)_
- **Comments and trailing commas are accepted**, as in `.json`, though the JSON-LD specification
  doesn't allow them. _(Assumption)_
- **Type errors have a path but no code snippet label**, as with Pkl and some YAML errors. Syntax
  errors do have one. A `Value` has no positions, so any that an error has is within a map key that
  was parsed as a number, or a string that a setting parsed itself. It's removed from the message,
  as it isn't a position in the file. Mapping a renamed key
  back to its position needs a JSON parser that keeps spans, which is too much for a basic version.
  The path uses setting names, as validation errors do, so with `listen` as an alias of `port` it
  says `port`. _(Assumption)_

## Steps

### 1. Share JSON content cleanup

**Files:** `crates/schematic/src/config/formats/json.rs`

Move the comment stripping and the blank content check out of `JsonFormat::parse` into a
`pub(super) fn prepare_content(source: &Source, content: &str) -> Result<String, ConfigError>`, and
call it from there. Behaviour doesn't change.

**Verify:** `cargo test -p schematic` passes with no test changes.

### 2. Load documents with inline contexts

**Files:** `crates/schematic/src/config/formats/json_ld.rs` (new),
`crates/schematic/src/config/formats/mod.rs`, `crates/schematic/tests/json_ld_test.rs` (new)

Add the format, gated on `json` and re-exported like the others:

```rust
pub struct JsonLdFormat { /* private */ }

impl JsonLdFormat {
    /// `vocab` is an absolute IRI that setting names are appended to as is,
    /// so it normally ends in `#` or `/`.
    pub fn new(vocab: impl Into<String>) -> Self;
}
```

`should_parse` accepts the `jsonld` extension. `parse` has four stages:

1. `prepare_content` from step 1.
2. `serde_json::from_str` into a `Value`. An error becomes a `ParserError` with path `.` and a span
   from `create_span`, as TOML does for syntax errors.
3. Resolve the keys, as described below.
4. Deserialize the resolved `Value` through `serde_path_to_error`, with `span: None`.

**The active context** holds an optional vocabulary and a map of terms. Each term has an optional
IRI (or `@id`/`@type`, for a keyword alias), whether it can be used as a prefix, and whether its
value is `@json` or an `@index` container. It starts with the app's vocabulary and no terms, so a
document with no `@context` loads as plain JSON would, other than the keys listed under "Edge
cases".

**Resolving a value:** arrays resolve each item, and scalars are returned as they are. For an
object:

1. If it has `@context`, wherever that sits among the keys, apply it to a new context that inherits
   from the active one, and drop the key. This applies to nested objects too, and lasts for that
   object and everything in it.
2. Rename each remaining key using the table below, keeping the order.
3. Resolve its value, with two exceptions. If the key's term is `@json`, the value is kept verbatim.
   If it's `@index` and the value is an object, that object's own keys are all data, even `@context`
   and other keywords, so they're kept and only its values are resolved.
4. If two keys end up with the same name, fail and name both.

| Key, first match wins                                | Becomes                              |
| ---------------------------------------------------- | ------------------------------------ |
| `@id`, `@type`                                       | Itself                               |
| Any other JSON-LD 1.1 keyword, like `@graph`         | Error: not supported                 |
| A term set to null                                   | Dropped, as the document asked for   |
| A term                                               | The term's IRI or keyword            |
| Empty, or `@` followed only by letters               | Itself                               |
| `_:` or `x://` form                                  | Itself, as an IRI                    |
| `prefix:suffix`, where the prefix is a usable term   | The prefix's IRI and the suffix      |
| Anything else with a colon after its first character | Itself, as an IRI                    |
| Anything else, with a vocabulary                     | The vocabulary and the key           |
| Anything else, without one                           | Error: the context doesn't define it |

If the result is an IRI that starts with the app's vocabulary and has something after it, the name
is that remainder. Otherwise it's the whole IRI.

**Applying a context:** an array applies each entry in turn. `null` resets to an empty context, with
no vocabulary, as the specification says. A string is an error until step 3. Any other type is an
error. For an object, handle `@version` and `@vocab` first, then the terms:

- `@version` must be `1.1`, and has no effect.
- `@vocab` is null, or an absolute or prefixed IRI, resolved against the context so far. A prefix that
  the same object defines is an error, as it isn't defined yet, and the specification would silently
  read it as an absolute IRI.
- Any other key starting with `@` is an error, including `@base`, `@language`, `@import`,
  `@propagate`, and `@protected`.
- A term is null, a string, or an object with `@id`, `@type`, `@container`, and `@prefix`. Any other
  entry in that object is an error, which covers `@reverse`, `@nest`, and scoped `@context`.
  - The term itself can't be empty.
  - A string is shorthand for an object with that `@id`. A null `@id` is the same as a null term.
  - An `@id` is resolved like a key, but isn't reduced to a setting name. It must give an IRI,
    `@id`, or `@type`. Without an `@id`, or with one equal to the term, the term is resolved as if
    undefined, so `{ "port": "port" }` is allowed. The one difference is a term like `cfg:port`: any
    prefix that the context defines with an IRI applies to it, even one that can't be used as a prefix
    by a key, as the specification only checks that when resolving keys and `@id`s.
  - If the term has a `/`, or a `:` that isn't its first or last character, resolving it as if
    undefined must give the same IRI as its `@id`. Otherwise it's an error, so a full IRI can't be
    redefined. It can still be null, which drops its key. This resolves the term as a key, so the
    difference above doesn't apply: if `cfg` can't be used as a prefix by a key, giving `cfg:port`
    its full IRI as an `@id` is an error.
  - A string term without `:` or `/`, other than one equal to its own `@id`, can be a prefix if its
    IRI ends in one of `:/?#[]@`, or is a blank node. An object term can only with `"@prefix": true`. `@prefix` must be a boolean, and is an
    error on a term with `:` or `/`, as is `true` on one that aliases `@id` or `@type`.
  - `@type` may be any string, but only `@json` has an effect, as values stay as written.
  - `@container` may be `@set`, `@list`, or `@index`, or an array of one of them. Only `@index` has
    an effect.

A term may refer to another defined later in the same object, directly or through its prefix. Define
terms recursively, tracking which are in progress, and fail on a cycle, such as `a` to `b` to `a`,
or `"a": "a:x"`. Also fail once 128 are in progress, the same as `serde_json`'s limit on nested JSON,
as a longer chain could overflow the stack. This follows the
[Create Term Definition](https://www.w3.org/TR/json-ld11-api/#create-term-definition) and
[IRI Expansion](https://www.w3.org/TR/json-ld11-api/#iri-expansion) algorithms, limited to the
features above.

Errors from resolving are a `ParserError` with `span: None` and the dotted path to the key as the
document wrote it, such as `server.@context.port`. Array items are written as `servers[0]`, as
`serde_path_to_error` does, including those of an `@context` array.

**Verify:** `cargo test -p schematic --test json_ld_test`, covering the cases under "Testing" other
than preloaded contexts.

### 3. Support preloaded contexts

**Files:** `crates/schematic/src/config/formats/json_ld.rs`,
`crates/schematic/tests/json_ld_test.rs`

Add a builder method that registers a context document under its URL:

```rust
pub fn with_context(self, url: impl Into<String>, document: serde_json::Value) -> Self;
```

A string context is looked up by its exact text, so a relative URL only matches if it was registered
in that form. The document must be an object with an `@context`, whose value is applied as if it
were inline. It may refer to other registered URLs, so track those being applied and fail on a
cycle. For an unregistered URL, the error names the URL and `JsonLdFormat::with_context`.

An error within a registered document has the path of the URL in the file being loaded, as that is
the file the error shows. Its message names the URL and the key within that document.

**Verify:** `cargo test -p schematic --test json_ld_test`.

### 4. Explain a `.jsonld` file that no format accepts

**Files:** `crates/schematic/src/config/error.rs`, `crates/schematic/tests/errors_test.rs`

`no_matching_format` needs its own help for `jsonld`, as both existing messages are wrong for it:
neither enabling `json` nor calling `ConfigLoader::new` registers this format. With `json` enabled,
say that a `JsonLdFormat` has to be added with `ConfigLoader::add_format`. Without it, say to enable
the feature first, then the same.

**Verify:** a new test in the `no_matching_format` module of `errors_test.rs` loads `code.jsonld`
with `ConfigLoader::new` and checks the help. The existing test there still passes. The message
without `json` can't be tested there, as dev-dependencies always enable it, so check it by reading,
and run `cargo build -p schematic` to confirm that it compiles.

### 5. Document it

**Files:** `crates/schematic/src/config/formats/json_ld.rs`, `README.md`, `CHANGELOG.md`,
`AGENTS.md`

- Rustdoc on `JsonLdFormat`: an example that registers it, what is supported, that values are never
  changed, and how `@type: @json` and `@container: @index` protect maps with arbitrary keys, other
  than flattened ones.
- `README.md`: add JSON-LD to the list of formats, noting that it has to be registered.
- `CHANGELOG.md`: an entry in a new `#### 🚀 Updates` section under "Unreleased", above "Internal".
- `AGENTS.md`: under "Decided semantics", record that JSON-LD only resolves keys, why it doesn't
  expand and compact, and that unsupported features are errors.

**Verify:** `cargo test -p schematic --doc --features json` runs the example, and
`cargo fmt --all --check` passes.

## Edge cases

- **No `@context`**: loads as `.json` does, with two exceptions at any depth, map keys included. An
  unsupported keyword such as `@index` is an error, and a key written as the full IRI of a setting
  is reduced to its name (step 2).
- **`@context` after the keys it affects**: still applies to them (step 2).
- **Maps with arbitrary keys** (`HashMap<String, T>`): keys are resolved like any other, since a
  format can't tell a map from a config. Besides the exceptions above, they come back unchanged
  unless the document defines a term or prefix that matches one, or changes `@vocab`. `@json` or
  `@index` on the map's term prevents all of these (step 2).
- **Flattened maps**: can't be protected that way, as their keys sit among the config's own and have
  no term. This is a limit to document (step 5).
- **`port` and `cfg:port` in one object**: an error naming both (step 2).
- **The same key written twice**: the last one wins, as `serde_json::Value` keeps only that. `.json`
  reports a duplicate field for a setting. Accepted for now.
- **`extends`**: its value is untouched, so relative paths and URLs behave as they do today. Each
  extended file uses the format for its own extension.
- **Content after the document**: an error, where `.json` ignores it, as `serde_json::from_str`
  checks for it (step 2).
- **Integers beyond 64 bits**: become floats in a `Value`, so a `u128` setting can't hold one from a
  `.jsonld` file. Accepted for now.
- **Many nested contexts**: each borrows the terms of the one it's within and only holds its own, so
  inherited terms are never copied.
- **A very long IRI**: a key of another vocabulary is given to serde under its full IRI, so memory
  grows with the length of the IRI and the number of keys that use it. A 200 KB file made to do this
  uses hundreds of MB. Accepted, as config files are expected to come from a trusted source.

## Testing

Integration tests go in `crates/schematic/tests/json_ld_test.rs`, using `ConfigLoader::code` with a
`.jsonld` name. Cover:

- **Every row of the key table**, at the root and within a nested config.
- **Values that expansion would have changed**: a list of one item, nested lists, a null in a map of
  options, and an empty list and map. Each must load the same as from `.json`.
- **Contexts**: arrays, null, nested `@context`, terms defined out of order, a term equal to its own
  `@id`, a cycle, a redefined full IRI, and each unsupported keyword.
- **Maps**: a colliding key with and without `@index` and `@json`, and an `@context` key in an
  `@index` map.
- **Another vocabulary's keys**: denied by default, kept as IRIs by a flattened map, and ignored
  with `allow_unknown_fields`. Never read as the app's setting.
- **`@type`** as a renamed setting, as the tag of an internally tagged enum, and undeclared.
- **Errors**: the path and message of a syntax, type, unknown field, and context error, and that
  `set_help` text is included.
- **Layers**: a `.jsonld` file that extends a `.json` file, using `create_empty_sandbox`.
- **Preloaded contexts**: found, unregistered, missing `@context`, one referring to another, and a
  cycle.

Then run what `AGENTS.md` asks for: `cargo test --workspace`,
`cargo clippy --workspace --all-targets`, `cargo fmt --all --check`, and
`cargo build -p schematic --no-default-features --features config,json`.

## Risks

- **Users expect full JSON-LD.** A document using `@graph` or `@value` fails to load. The errors
  name the unsupported feature, and the rustdoc lists what works.
- **Published contexts may be rejected.** One unsupported entry, such as `@protected` or a scoped
  `@context`, fails the whole context, even if the document never uses it. The app has to register a
  trimmed copy. If that proves annoying, term errors could be deferred until the term is used.
- **Moving to a real processor later would change results** for lists, nulls, and maps, so it would
  have to be a separate format or an option. Nothing here blocks that.
- **Backing out** means removing one module, its export, and the help text. No existing format or
  public trait changes.
