# Config formats

A format turns the text of a config source, such as a file, a code snippet, or the body of a URL,
into a partial config. This covers how a format is chosen, and how JSON-LD (`.jsonld`) is read,
which is the only format that has to be set up by the app. Pkl is given a file path to evaluate,
rather than text.

## Flow chart

```mermaid
flowchart TD
    A["ConfigLoader"] -->|"source"| B{"SourceFormat::should_parse"}
    B -->|"no format accepts it"| C["ConfigError::NoMatchingFormat"]
    B -->|"another format"| P["Partial config"]
    B -->|".jsonld"| D["prepare_content"]
    D -->|"stray slash"| S["ConfigError::JsonStripCommentsFailed"]
    D -->|"JSON without comments"| E["serde_json::from_str"]
    E -->|"Value"| F["resolve_value"]
    G["Registered contexts"] -->|"by exact URL"| F
    F -->|"Value with setting names"| H["serde_path_to_error::deserialize"]
    H --> P
    E -->|"syntax error, with a span"| X["ParserError"]
    F -->|"context or key error"| X
    H -->|"type or unknown field error"| X
```

## Behaviour

### Choosing a format

- The first registered format that accepts a source parses it. Formats are asked in the order they
  were added, and each of the built-in ones goes by the file extension.
- `ConfigLoader::new` registers a format for each enabled feature: `json` (`.json`, `.jsonc`),
  `pkl`, `ron`, `toml`, and `yaml` (`.yaml`, `.yml`). None of these features is on by default.
- `JsonLdFormat` is part of the `json` feature, as it adds no dependency, but isn't registered by
  `ConfigLoader::new`, as only the app knows its vocabulary IRI.
- A source that no format accepts is an error. Its help says which feature to enable or, for
  `.jsonld`, to add a `JsonLdFormat` with `ConfigLoader::add_format`. For any other extension, or if
  the feature is already enabled, it asks whether a format is registered.
- A format sees the source and its text, but no setting names or schema. Unknown fields are reported
  by the partial when it's deserialized.

### JSON-LD: the basics

- Only keys are resolved. Each is turned into an IRI using the document's `@context`, then into the
  setting that has that IRI. Values are read as plain JSON.
- A setting's IRI is the app's vocabulary IRI followed by its serde name, at every level of nesting.
- A key whose IRI starts with the vocabulary IRI, and has something after it, becomes that
  remainder. Any other IRI is kept whole, so a key of another vocabulary, like
  `https://schema.org/name`, never reaches a setting called `name`. It's then treated like any
  unknown field: denied by default, kept by a flattened map, and ignored with
  `allow_unknown_fields`.
- Comments, trailing commas, and blank content are accepted, as in `.json`, though the JSON-LD
  specification doesn't allow them.
- Without a `@context`, keys are read as in `.json`, with two exceptions at any depth, map keys
  included: an unsupported keyword is an error, and the full IRI of a setting is reduced to its
  name.
- `extends` works as it does in any format. Each extended file uses the format of its own extension.

### JSON-LD: resolving keys

An object's `@context` is taken out first, as described below. The other keys keep their order, and
each becomes the first match in this table:

| Key                                                  | Becomes                              |
| ---------------------------------------------------- | ------------------------------------ |
| `@id`, `@type`                                       | Itself                               |
| Any other JSON-LD 1.1 keyword, like `@graph`         | Error: not supported                 |
| A term set to null                                   | Dropped, with its value              |
| A term                                               | The term's IRI, `@id`, or `@type`    |
| Empty, or `@` followed only by letters               | Itself                               |
| `_:` or `x://` form                                  | Itself, as an IRI                    |
| `prefix:suffix`, where the prefix is a usable term   | The prefix's IRI and the suffix      |
| Anything else with a colon after its first character | Itself, as an IRI                    |
| Anything else, with a vocabulary                     | The vocabulary and the key           |
| Anything else, without one                           | Error: the context doesn't define it |

- Two keys of an object that end up with the same name are an error that names both.
- `@id` and `@type` are passed on like any other key, so they're unknown fields in a config that
  doesn't declare them. A setting can take one with `#[setting(rename = "@id")]`, and `@type` can be
  the tag of an enum. Their values aren't resolved.
- The keys of a map are resolved like any other, as a format can't tell a map from a config. One
  that matches a term or prefix is renamed or dropped, and another `@vocab`, or none, affects every
  plain key. A term for the map's own key prevents that:
  - `"@type": "@json"` keeps the whole value verbatim.
  - `"@container": "@index"` keeps the keys of the map itself, even `@context` and other keywords.
    Its values are still resolved.

### JSON-LD: contexts

- A `@context` can be in any object, and applies to that object and everything in it, wherever it
  sits among the keys. It inherits the vocabulary and terms of the object it's within, and doesn't
  affect siblings.
- Its value is an object, a URL, null, or an array of these that are applied in turn. Null drops
  every term and the vocabulary, including the app's.
- A URL refers to a document that the app registered, matched by its exact text. The document must
  be an object with a `@context`, which is applied as if it were inline, and anything beside it is
  ignored. It may refer to other registered documents, but not in a cycle. Contexts are never
  fetched, so any other URL is an error.
- In a context object, `@version` must be `1.1`, and has no effect. `@vocab` is null, or an absolute
  or prefixed IRI, and is applied before the terms. Any other key that starts with `@` is an error.
- A term is one of these:
  - Null, or an object whose `@id` is null, which drops the key.
  - A string, which is short for an object with that `@id`, other than in when it can be a prefix.
  - An object with any of `@id`, `@type`, `@container`, and `@prefix`. Any other entry is an error.
- An `@id` is resolved like a key, and must give an IRI, `@id`, or `@type`. Without one, or with one
  equal to the term, the term is resolved as if it weren't defined.
- A term may refer to one that's written after it. A cycle is an error, as is a chain of more than
  128 terms that are each waiting for the next to be defined.
- A term can be used as a prefix by a key or an `@id` in two cases. Neither allows a `:` or `/` in
  the term.
  - It's a string that differs from the term, and its IRI ends in one of `:/?#[]@` or is a blank
    node.
  - It's an object with `"@prefix": true`, and isn't an alias of `@id` or `@type`.
- `@prefix` must be a boolean. It's an error on a term with a `:` or `/`, and can't be true on an
  alias of `@id` or `@type`.
- A term like `cfg:port` without an `@id` of its own uses the IRI of `cfg` even when `cfg` can't be
  used as a prefix by a key, as the specification only checks that for keys and `@id`s.
- A term with a `/`, or a `:` that isn't its first or last character, can't be given a different IRI
  from the one it would have as a key without the term. So if `cfg` can't be used as a prefix by a
  key, giving `cfg:port` its full IRI as an `@id` is an error.
- `@type` may be any string and `@container` may be `@set`, `@list`, or `@index`, alone or in an
  array of one. Only `@json` and `@index` have an effect.

### JSON-LD: errors

- Syntax, key, context, type, and unknown field errors are a `ParserError`, so they include the
  source's location and the help of `ConfigLoader::set_help`. The exception is a `/` that doesn't
  start a comment, which is a `ConfigError::JsonStripCommentsFailed` without either, as in `.json`.
- A syntax error has the path `.` and a span. The others have no span, as positions are lost once
  the document is a `Value`, and keeping them would need another JSON parser.
- A position at the end of a type error's message is removed, as it's within a string that was
  parsed on its own, like a map key that's a number, and not within the file.
- A key or context error has the path as the document wrote it, like `server.@context.port`. A type
  or unknown field error has the path with setting names, as validation errors do.
- An error within a registered document has the path of the URL in the file being loaded, as that's
  the file the error shows. Its message names the documents that led to it, and the key within the
  last one.

## Interface

```rust
pub trait SourceFormat<T: DeserializeOwned> {
    fn should_parse(&self, source: &Source) -> bool;
    fn parse(&self, source: &Source, content: &str, cache_path: Option<&Path>)
        -> Result<T, ConfigError>;
}

impl<T: Config> ConfigLoader<T> {
    pub fn add_format(&mut self, format: impl SourceFormat<T::Partial> + 'static) -> &mut Self;
}

impl JsonLdFormat {
    /// `vocab` is an absolute IRI that setting names are appended to as is, so it
    /// normally ends in `#` or `/`.
    pub fn new(vocab: impl Into<String>) -> Self;
    /// Registering a URL again replaces its document. An invalid document is an
    /// error once it's used.
    pub fn with_context(self, url: impl Into<String>, document: serde_json::Value) -> Self;
}
```

## Design decisions

- **JSON-LD resolves keys only, rather than expanding and compacting the document**: expansion loses
  what configs depend on. `"a"` and `["a"]` expand to the same thing, nested arrays are flattened,
  and nulls are dropped. The established crate, `json-ld`, also needs Rust 1.96 as of 0.22, where
  `schematic` declares 1.90, and the older 0.21 is superseded. Switching to a real processor would
  change how lists, nulls, and maps load, so it would have to be a separate format or an option.
- **One vocabulary IRI for every setting**: matching is only joining and stripping strings, and
  needs no setting names. An IRI per setting would need changes to the derive.
- **Contexts are never fetched**: loading a config shouldn't depend on the network, or on what a URL
  returns that day.
- **Unsupported JSON-LD features are errors**, rather than being ignored, so a document never loads
  with a different meaning than it was written with. A term's `@type`, `@set`, and `@list` are
  accepted, as they're common and only describe a value that's already written as the config
  expects.
- **`@vocab` can't use a prefix that the same object defines**: this is stricter than the
  specification, which reads `cfg:` as an absolute IRI there, as the prefix isn't defined yet. Every
  key would silently get the wrong IRI.
- **The limit on a chain of terms** is there because each term being defined takes up some of the
  stack, and a long enough chain would abort the process. The nesting limit of `serde_json` doesn't
  apply, as terms are written as a flat list.
- **A nested context borrows the one it's within** and only holds its own terms, so that a document
  with many of them doesn't copy every term for each.

## Limits

- JSON-LD support is a basic subset, not a conforming processor. A published context may be rejected
  for one unsupported entry, such as `@protected`, even if the document doesn't use it. The app can
  register a trimmed copy. If that proves annoying, the errors of a term could be deferred until
  it's used.
- JSON-LD is only loaded, never rendered, and generated JSON Schemas and templates don't allow a
  `@context`.
- A flattened map can't be protected from having its keys resolved, as they're written among the
  config's own, so there's no key to define a term for.
- Some JSON is read differently from `.json`, as the document is a `Value` first. The last of a
  repeated key wins, content after the document is an error, an integer beyond 64 bits becomes a
  float, and a type that borrows a `&str` can't be deserialized.
- Files are expected to come from a trusted source. Each term, and each key of another vocabulary,
  holds its full IRI, so a small file can use hundreds of MB with a very long IRI that many keys
  use, or with thousands of terms that each extend the one before.

**Code:** [`json_ld.rs`](../../crates/schematic/src/config/formats/json_ld.rs),
[`json.rs`](../../crates/schematic/src/config/formats/json.rs),
[`source.rs`](../../crates/schematic/src/config/source.rs),
[`loader.rs`](../../crates/schematic/src/config/loader.rs),
[`error.rs`](../../crates/schematic/src/config/error.rs) ·
**Tests:** [`json_ld_test.rs`](../../crates/schematic/tests/json_ld_test.rs),
[`errors_test.rs`](../../crates/schematic/tests/errors_test.rs)
