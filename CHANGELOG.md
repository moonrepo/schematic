# Changelog

## Unreleased

#### 🚀 Updates

- Added a `JsonLdFormat`, behind the `json` feature, that loads `.jsonld` files, using their
  `@context` to work out which setting each key refers to, so that aliased, prefixed, and full IRI
  keys all reach the right one. Values are read as plain JSON.
  - It isn't registered by default, as it needs the vocabulary IRI that your setting names are
    appended to. Add it with
    `ConfigLoader::add_format(JsonLdFormat::new("https://example.com/config#"))`.
  - Contexts are never fetched. Use `JsonLdFormat::with_context` to register the document of each
    URL that a `@context` may refer to.
  - This is a basic subset of JSON-LD, not a conforming processor. It supports terms, prefixes,
    `@vocab`, `@id`, and `@type`, while an unsupported feature, like `@graph`, is an error.
- Updated the error for a `.jsonld` file that no format accepts to explain how to add a
  `JsonLdFormat`.

#### ⚙️ Internal

- Updated dependencies.

## 0.21.3

#### 🐞 Fixes

- Fixed a flattened map loading as empty, without an error, when any of its values failed to
  deserialize, like a `null` or a value of the wrong type, as serde discards the error of a
  flattened `Option`, which every partial setting is. Its error is now returned, prefixed with the
  key of the value that failed, like ``foo.version: invalid type: integer `2`, expected a string``.
  A flattened struct, or any other flattened setting, still loads as if it held nothing, as it may
  be absent.

## 0.21.2

#### 🐞 Fixes

- Fixed `PklSchemaRenderer` rendering the module of a nested config that an internally tagged
  variant holds as a full type, which made every property required and dropped its aliases, with
  `mark_struct_fields_required: false` too. The variant's class also declared the config's
  properties itself, in full, so a module amending one had to set them all. The class now extends
  the config's module, like
  `class TemplateVariableBoolean extends TemplateVariableBoolSetting { type: "boolean" }`, and the
  module is `open`.
  - A class that flattens a named struct extends its module in general, rather than declaring its
    properties again.
  - A nested config that an externally or adjacently tagged variant holds is rendered as a partial
    too, which it always should have been.
- Updated `TaggedType::to_schema` to mark the struct it creates around a value as `partial` when the
  value is, or holds, a partial config.

## 0.21.1

#### 🚀 Updates

- Added `SchemaType::Tagged`, a `TaggedType`, as the schema of a tagged enum variant. It holds the
  variant's `TagFormat` (external, internal, or adjacent), its name, and its value, untouched, apart
  from the tag, so a renderer can shape each format itself. A derived variant was a struct of its
  tag and value, or its value with the tag added, so code matching `SchemaType` exhaustively must
  handle it, and a renderer reading a union's variants finds a `Tagged` there. An externally tagged
  unit variant is still a literal, and an untagged variant its value.
  - `SchemaRenderer::render_tagged` renders the struct serde writes for the variant by default, from
    `TaggedType::to_schema`, so a custom renderer that only renders structs keeps its output.
  - `Schema::expand_tagged` replaces every tagged variant within a schema with that struct, for a
    renderer that reads the shape of structs. The Pkl, API docs, and template renderers do so.
  - A serialized schema writes a tagged variant as `{ "type": "Tagged", ... }`.
  - A partial's literal setting is now optional like any other, as a struct no longer holds a tag
    that has to be told apart.

#### 🐞 Fixes

- Fixed an internally tagged variant that holds a named struct inlining that struct's fields, rather
  than referencing it. TypeScript renders `({ type: 'git' } & GitSource) | ...` rather than an
  object literal per variant, and the struct is defined once, without the tag.
- Fixed `TypeScriptRenderer` leaving out a flattened field of a struct that's rendered in place,
  like a named enum variant's, and `ApiDocsRenderer` rendering it as a key of its own. Each is now
  intersected with the struct's own fields.
- Fixed an adjacently or externally tagged variant taking the description of the named type it
  holds, which left that type's definition without one, and repeated it on the field that holds it.

## 0.21.0

#### 💥 Breaking

- Updated `PartialConfig::finalize` to only run transforms and finalize nested configs. The loader
  now merges default values and environment variables as layers of their own, so calling `finalize`
  directly no longer applies them, a named variant's fields included: load the partial with
  `ConfigLoader::partial` instead. The hidden `finalize_nested` was removed, and a hand-written
  partial implements `finalize` for its transforms.
- Updated `PartialConfig::default_values` and `env_values` to take `&self`, the partial they go
  under or over, so that they hold what applies to what the sources set, like the variant an enum's
  sources picked. Read a config's own defaults with `T::default().default_values(&context)`, and add
  `&self` to a hand-written partial's, and to the hidden `env_values_with_prefix`. The derive no
  longer overrides `Config::default_partial`, which is now that call with a default context.
- Updated `ConfigLoadResult.layers` to begin with the default values and end with environment
  variables, so an index into it shifts by one.
- Added `StructType.allow_unknown_fields`, so a `StructType` written as a struct literal needs it,
  or `..Default::default()`. A type that only derives `Schematic` now follows serde, so its schema
  is open unless `#[serde(deny_unknown_fields)]`.
- Updated `#[derive(Config)]` to fail to compile when a config flattens a config that flattens a
  setting of its own, unless both have `#[config(allow_unknown_fields)]`. It already failed to load
  every setting of the flattened config, as serde can't deny unknown fields through it. The error
  names the fix.
- Updated the derives to fail on attributes that parsed but did nothing, rather than ignoring them:
  - `#[config(before_parse)]` on a `Config`, which only a `ConfigEnum` uses.
  - `#[setting(fallback)]` on a `Config` enum variant, which only a `ConfigEnum` uses.
  - `#[default]` on a `Config` enum variant, which was copied to the partial and failed to compile.
    Use `#[setting(default)]`.
  - `env_prefix` or `allow_unknown_fields` on an enum without named variants, which has no fields to
    read environment variables into or to deny, unless a tag gives `env_prefix` a variant to pick.
  - `tag` or `untagged` on a `Config` enum of only unit variants, which is written as strings.
  - `skip_deserializing_if`, which serde has no such attribute for.
  - `env` or `parse_env` on a `nested` setting, as a nested config reads its own variables. Use
    `env_prefix` instead.
  - `#[setting(nested, env_prefix)]` for a nested config without an `env_prefix` of its own, which a
    parent's prefix doesn't apply to. This fails to compile, through a hidden
    `PartialConfig::HAS_ENV_PREFIX` const, which a hand-written partial that reads the prefix sets.
- Updated `#[derive(Config)]` to panic on `#[serde(transparent)]`, which was ignored, as the partial
  is still written as a map. Derive `Schematic` for a transparent type, and use it as a setting.
- Added `Source::Memory`, the source of a partial added with `ConfigLoader::partial`, and
  `Source::Defaults` and `Source::EnvVars`, the loader's own layers, so a `match` on `Source` needs
  more arms. Adding either of the latter as a source is an error.
- Updated `merge::merge_hashmap` and `merge::merge_hashset` to accept any hasher. A direct call may
  now need its map's hasher named, like `HashMap::<_, _>::from_iter(..)`, while `#[setting(merge)]`
  is unaffected.
- Updated the env helpers to require a `FromStr` error that implements `Display`, which a variable
  that fails to parse now reports. This applies to settings read from the environment without a
  `parse_env`, and to `env::ignore_empty` and the `env::split_*` functions. A type whose error is
  `()`, say, no longer compiles as one.
- Updated `env::parse_bool` to fail on a value it doesn't recognize, which was `false`, and to treat
  an empty value as unset, rather than `false`. It now accepts `0`, `false`, `no`, `off`, `disable`,
  and `disabled` as false.
- Updated `ConfigError::InvalidDefaultValue` to a struct variant, `{ path, error }`, naming the
  setting, and added `ConfigError::TransformFailed { path, error }`, which a failing transform is
  now reported as, rather than `ConfigError::Handler`. A transform may return any error that
  implements `Display`.
- Updated `ConfigError::NoMatchingFormat` with a `help` field, which names the Cargo feature that
  adds a format for the source's extension, when it's disabled.
- Updated RON sources to fail on anything after the value, as `ron::from_str` does, rather than
  ignoring it.
- Updated `ConfigLoadResult.layers` to leave out an optional file that doesn't exist, rather than
  reporting it as an empty layer.

#### 🚀 Updates

- Updated `#[derive(Config)]`, `#[derive(ConfigEnum)]`, and `#[derive(Schematic)]` to report an
  attribute that fails to parse, like a misspelled `#[setting(defualt = 1)]`, as a compile error at
  the attribute, with darling's suggestion, rather than a panic printing the error's `Debug` output.
  Every such attribute is reported at once.
- Updated the derives' panics for a misused attribute to name the setting or variant, like
  ``Setting `port`: Cannot use `required` with `default`…``, as a panic only points at the derive.
- Updated `#[setting(default)]` to accept any expression, like `PathBuf::from("a").join("b")` or
  `60 * 60`, rather than panicking on one it didn't list. Only a string and a bare path are treated
  specially.
- Updated loading errors to name the right place:
  - A code source is reported by its file name, like `config.yml`, rather than the config's name.
  - Without the `schema` feature, the config's name comes from its type, like `AppConfig`, rather
    than `<unknown>`.
  - The final validation, of the merged result, names every source and the environment variables,
    when any were set, rather than only the last source, which may not have set what failed.
  - A failing default or transform names its setting, like `Invalid default value for port. ...`.
  - A variable that fails to parse names the type and the reason, like
    `Failed to parse "70000" into u16: number too large to fit in target type.`
- Updated parse errors to label where they happened in more formats:
  - A TOML syntax error is a `ConfigError::Parser`, with the file, a snippet, and the loader's help,
    rather than a bare message.
  - A YAML type or unknown field error is located by deserializing the content directly, as merge
    keys go through a value first, which has no location. It's left unlocated when that fails
    elsewhere, because of a merge key.
  - A RON data error is located, as a syntax error was, at the token it's about.
- Added `Debug` for `ConfigLoadResult`, so `load().unwrap_err()` compiles.
- Updated a map of nested configs whose key doesn't implement `Display`, which validation errors
  need, to fail to compile at the setting's type, rather than at the derive.
- Added named enum variants to `#[derive(Config)]` and `#[derive(Schematic)]`, like
  `File { path: String }`. Each field is a setting, like a struct's: optional within the partial,
  with its own `default`, `env`, `merge`, `nested`, `parse_env`, `required`, `transform`, and
  `validate`. Two layers picking the same variant are merged field by field, and a layer picking
  another replaces it. The defaults and environment variables of a variant's fields are applied
  whenever it's picked, as the layers are read for the variant the sources picked, and
  `ConfigLoadResult.layers` reports them. A field's validation errors are reported under the
  variant, like `source.url.address`. Untagged and internally tagged named variants are supported
  too, and each is a struct in the schema.
  - The fields take the variant's `#[serde(rename_all)]`, or the enum's `rename_all_fields`.
  - An enum with a named variant denies unknown fields, so it now accepts
    `#[config(allow_unknown_fields)]`.
  - An enum with a named variant accepts `#[config(env_prefix)]`, which derives a key for each field
    of every named variant, like `SOURCE_PATH`. A variable fills in a field of the variant a source
    or the default picked, and never picks one. The keys appear in `Config::settings()` and the
    schema, like a struct's, so TypeScript and templates render them. A parent's
    `#[setting(nested, env_prefix)]` adds its prefix to them, as for a struct, and an optional enum
    that no source provided reads those of its default variant, as an optional struct does.
  - `extend` fails to compile within a variant, as does an attribute on the variant that its fields
    hold instead, like `nested` or `validate`.
- Added picking a `Config` enum's variant from an environment variable. A tagged enum, with serde's
  `tag`, and `#[config(env_prefix)]` derives a key from its tag, so `tag = "type"` with
  `env_prefix = "AUTH_"` reads `AUTH_TYPE`. Its value is matched against the variants' names and
  aliases, and the variant it names replaces one a source picked, with its fields filled in from
  their defaults and variables, while naming the variant a source picked keeps what it holds. A unit
  variant, a named variant, or one holding nested configs can be picked, and the key is reported on
  the tag in the schema, so TypeScript renders `@env`.
- Added the default values and environment variables to `ConfigLoadResult.layers`, as
  `Source::Defaults` first and `Source::EnvVars` last, each when it sets something, so a value can
  be traced to the layer that set it. They're the layers that were merged, so a default handler that
  isn't idempotent, like one finding an unused port, reports the value that was used. Both are read
  against the sources, so they hold those of the variant an enum's sources picked, and of an
  optional nested config only when it's present. The variables are read first, as a tag's variable
  can pick the variant whose defaults apply, and the defaults go under every other layer merged
  together, so a later layer picking a variant gets its defaults.
- Updated schemas to describe what serde accepts more closely:
  - An `Option` field is optional, as serde fills in an omitted one with `None`, so it's no longer
    in JSON Schema's `required`, and TypeScript renders it as `name?: T | null`. api_docs tags it as
    optional as well as nullable.
  - A `#[setting(required)]` `Option` field is described by the type it holds, as it must be given a
    value, which `null` isn't.
  - A struct that accepts unknown fields, a config with `#[config(allow_unknown_fields)]` or a
    `Schematic` type without `#[serde(deny_unknown_fields)]`, no longer renders
    `additionalProperties: false` in JSON Schema.
  - A struct with `#[serde(transparent)]` is described by its one field.
  - JSON Schema renders an integer as `"type": "integer"` rather than `"number"`, with its kind's
    range, like `0` to `255` for a `u8`. An explicit bound narrows the range but can't widen it, and
    a 64-bit bound, which a JSON number can't hold exactly, is left out.
- Added `validate::min` and `validate::max`, which bound a number on one side, next to
  `validate::in_range`.
- Added `IntoValidateErrors`, so that a validator may return several errors, as a
  `Vec<ValidateError>`, or a garde `Report`, rather than only one. `ValidateResult` and `Validator`
  are unchanged, so existing validators work as before.
- Added `#[config(validate = func)]`, which validates a config as a whole, after its settings, for
  rules across settings, like a minimum that must be below a maximum. It receives the partial, and
  works on structs and enums.
- Updated a `ValidateError` at the root of a config, like one from `#[config(validate)]`, to render
  as only its message, rather than `.: message`.
- Added `Path::is_empty`.
- Added `ConfigLoader::partial`, which adds a partial that's already in memory, like one parsed from
  CLI arguments, as a layer, without first serializing it into a format for `code`. It's merged in
  the order it was added, validated, reported in `ConfigLoadResult.layers`, and may extend other
  sources, a relative file resolving against the working directory. Like every layer, it sits below
  environment variables.
- Added merge functions that configs commonly write for themselves:
  - `merge::merge_partials`, which deep merges a map of nested configs by key, for
    `#[setting(nested, merge = merge_partials)]`, as a nested collection is otherwise replaced. It
    supports `HashMap`, `BTreeMap`, and `IndexMap`, through the new `merge::MergeableMap` trait.
  - `merge::append_vec_unique`, which appends only the items a `Vec` doesn't contain yet, so a
    source that lists a default again doesn't repeat it.
  - `merge::merge_iter`, which extends any collection that implements `Extend`.
  - `merge::merge_indexmap` and `merge::merge_indexset`, with the `type_indexmap` feature.
- Added `MergeList<T>`, a list setting whose sources each choose how it merges. A source writes a
  list to replace the previous items, or a map with any of `prepend`, `append`, and `replace` to
  merge with them. The derive merges it with the new `merge::merge_list` without a `merge` of its
  own, knowing the type by name, so an alias needs `#[setting(merge = merge::merge_list)]`. It
  derefs to a slice, the length validators accept it, and its schema is a union of both forms. Items
  are plain values, not nested configs.
- Updated `merge::merge_hashmap` and `merge::merge_hashset` to support any hasher, like
  `FxHashMap`'s, and `merge::merge_btreemap` and `merge::merge_btreeset` to no longer require
  `Hash`.
- Added `ConfigError::ExtendsCycle`, returned when the sources a config extends form a cycle, such
  as `a.json` extending `b.json` which extends `a.json`, rather than overflowing the stack. It lists
  every source in the cycle.
- Added `SchemaField.default`, the default of a field, which takes precedence over a default within
  the schema of its type. `SchemaField::get_default` returns either. A literal `#[setting(default)]`
  is now recorded here, rather than in the schema of the field's type, which a named type shares
  with every field that uses it.
- Updated a string literal `#[setting(default)]` to also accept a type that only implements
  `FromStr`, like `IpAddr` and `SocketAddr`, when it doesn't implement `TryFrom<&str>`.
- Updated `#[setting(nested)]` to resolve the nested config by the path it was written as, so a
  config from another module, like `child::Child`, no longer needs its partial imported.
- Added a `context` field to `#[setting(nested)]`, a function that maps the parent's context to the
  nested config's own, like `fn(&AppContext) -> &PluginContext`, so a config with another context,
  such as one from a library, can be nested. `schematic::context::unit` passes `()`, for a config
  without a context. It's also supported on enum variants.
- Added `SchemaGenerator::render`, which returns the rendered output as a string, rather than
  writing it to a file like `generate`.
- Updated `SchemaRenderer`'s `render_*` methods to default to an error naming the renderer and the
  type, so a custom renderer only implements the types it supports.
- Updated every schema type except `LiteralType` to default each of its fields when deserialized
  with `schema_serde`, so a hand-written schema only needs the fields it sets. A missing schema is
  `Unknown`, so an `ArrayType` without `items_type` holds any value, and an `IntegerType` or
  `FloatType` without `kind` is a `usize` or `f32`. A literal still requires its value.
  Serialization is unchanged.
- Updated `#[setting(nested)]` to be accepted on a value of an enum variant, like
  `Both(#[setting(nested)] Child, bool)`, so a variant can hold a nested config alongside plain
  values. Previously it could only mark the whole variant, and panicked on any value that wasn't a
  config. It also takes `context` there.
- Updated `#[setting(nested)]` to support a generic config, like `Wrapper<String>`, including within
  an `Option` or a collection, and a type parameter that is a config itself. Previously the derive
  looked inside the type arguments for the config, and panicked on `String`.
- Updated `#[setting(nested)]` to support a config that holds its own type, like
  `next: Option<Box<Self>>`, which keeps the `Box` in the partial. Without a `Box` or a collection,
  the derive panics, as the type would have an infinite size.
- Updated `#[setting(nested)]` to support any collection that `collect` can build, including
  `VecDeque`, `LinkedList`, and `BinaryHeap`. A type the derive can't rebuild now panics, rather
  than silently emptying it.
- Updated `#[setting(nested)]` to support a collection whose items aren't its last type argument,
  like `SmallVec<[Child; 4]>` and `ArrayVec<Child, 4>`. Previously the derive panicked, unable to
  find the config.
- Added schemas for more external types, each behind a Cargo feature:
  - `type_arrayvec`: `ArrayVec`, whose capacity is its maximum length, and `ArrayString`.
  - `type_compact_str`: `CompactString`.
  - `type_hashbrown`: `HashMap` and `HashSet`.
  - `type_jiff`: `Timestamp`, `ZonedDateTime`, `Span`, `SignedDuration`, and the civil `Date`,
    `DateTime`, `Time`, and `ISOWeekDate`. Only `Timestamp` and `Date` have a format, as the others
    are written or read in forms that `date`, `date-time`, `time`, or `duration` reject, like
    `1h 30m`.
  - `type_smallvec`: `SmallVec`.
  - `type_smol_str`: `SmolStr`.
- Updated `JsonSchemaRenderer` to honour `inline_subschemas`, which was accepted but ignored. Named
  types are rendered in place, and only the target of a cycle remains a definition.
- Updated `JsonSchemaRenderer` to put definitions where `definitions_path` points, such as
  `#/$defs/`, and to render a tuple with `prefixItems` when the meta schema is draft 2020-12.

#### ⚙️ Internal

- Made `miette`, `serde`, `serde-content`, `thiserror`, and `tracing` optional, so they're only
  compiled with the `config` feature (and `miette` with `schema`), and `convert_case` only with
  `config` or the TypeScript and Pkl renderers. A build without features compiles 22 crates rather
  than 40, and one with only `schema`, 29 rather than 42.
- Updated the `env`, `extends`, `url`, and `validate` features to enable `config`, as they only
  apply to configs, and compiled their dependencies for nothing without it.
- Made `schematic_macros` optional, so it's only compiled with `config` or `schema`, the features
  that re-export its derives. Cargo 1.100's `unused_dependencies` lint warned about it without them.

- Merged the code that rebuilds a setting through its layers, when converting a partial into a full
  config and when finalizing nested configs, into one helper. Generated code is unchanged.
- Reorganized the hidden `schematic::internal` module by domain (`layers`, `env`, `merge`,
  `validate`, `defaults`, `untagged`, `settings`, `config_enum`, `schema`), with nothing re-exported
  from its root, and removed the helpers only the old derive called. Generated code calls each by
  its full path, rather than through `use schematic::internal::*`, which shadowed a user's function
  of the same name passed to a setting attribute, like `validate`.
- Moved what generated code did that doesn't depend on the derive into those helpers: finishing
  validation and environment reads, picking a tagged enum's variant from its variable, attempting
  the variants of an untagged `Deserialize`, validating a missing nested config, building the
  schemas of tagged variants and partials, and converting a `ConfigEnum`'s fallback. Generated code
  is shorter, and behaves the same.

#### 🐞 Fixes

- Fixed a config with a flattened map, like `#[setting(flatten)] extra: HashMap<String, String>`,
  rejecting every key the map collects, unless `#[config(allow_unknown_fields)]`. Its partial no
  longer denies unknown fields, as the map collects them. An explicit
  `#[serde(deny_unknown_fields)]` is still respected.
- Fixed config templates leaving out the settings of a flattened struct. They're now rendered
  alongside the struct's own, including those of a flattened struct within another. TOML, which
  rendered a flattened struct as a table of its own, failed to load.
- Fixed the default value of a root enum's default variant, like `#[setting(default = "auto")]` on
  `Named(String)`, not being applied when loading, while `Default` applied it.
- Fixed `Config::settings` reporting a unit variant of an enum that also holds values with an empty
  `type_alias`. It's now the variant's name, as in an enum of only unit variants.

##### Schema

- Fixed a partial schema making the tag of an internally tagged variant optional and nullable, like
  `type?: 'Qux' | null` in TypeScript, while serde requires it of every layer.
- Fixed a skipped setting, with `#[setting(skip)]` or `#[serde(skip)]`, requiring its type to
  implement `Schematic`, and registering that type's schema. It's now left out of the schema like an
  excluded one, rather than hidden, as it's never read or written.

##### Config

- Fixed a hand-written `PartialConfig` being skipped when nested within a derived config. Its
  `validate` was never called, as a parent called the hidden method that derived partials implement
  instead, and its `env_values` was ignored under a parent's `#[setting(nested, env_prefix)]`.
  - Nested configs are now validated through `validate`, with its errors reported under the
    setting's path, and any other error it returns reported at that path.
  - The hidden `env_values_with_prefix` now defaults to `env_values`, and `env_values` defaults to
    none, so a hand-written partial that implemented only `env_values_with_prefix` must implement
    `env_values` too.
- Fixed the default values and environment variables of a nested config being applied again by every
  config above it, which a merge that appends, like `merge::append_vec`, repeated. A setting
  defaulting to `["d"]` within a nested config loaded as `["d", "d"]`, and once more for each level
  of nesting. They're now applied once, by the outermost config. Items of a nested collection are
  still finalized in full, as no layer holds their defaults.
- Fixed `rename_all` casing an enum variant differently to serde when it holds consecutive capitals,
  as serde splits before every one. `MacOS` in kebab case is now `mac-o-s`, like serde accepts,
  rather than `mac-os`, which is what `Display`, `FromStr`, and schemas used before. A `ConfigEnum`
  with `before_parse` still parses the loosely cased form.
- Fixed a raw identifier, like `r#type`, keeping its `r#` in the setting's name, env var, validation
  path, and schema.
- Fixed a source extended more than once, like a base that two other sources extend, being loaded
  once for each of them. It's now loaded once, where it's first extended.
- Fixed RON sources requiring every setting to be written as `Some(..)`.
- Fixed a JSON source of only whitespace or comments failing to parse, while an empty one passed.
- Fixed `is_secure_url` accepting a plain HTTP URL that only mentioned `localhost` or `127.0.0.1`,
  such as in its query string. Plain HTTP is now only allowed when the host itself is `localhost`,
  `127.0.0.1`, or `[::1]`, and an `HTTPS://` scheme is matched case insensitively.
- Fixed a value starting with `www`, like `www/base.json`, being treated as a URL. It must now start
  with `www.`.
- Fixed a nested config's own `env_prefix` being read after one passed down by
  `#[setting(nested, env_prefix)]`, rather than before it, so that the parent's variable won when
  both were set.
- Fixed `Config::settings()` overflowing the stack for a config that holds its own type. A nested
  config already being collected is left without its settings.
- Fixed a field-level `#[serde(default = "fn")]` being ignored when loading, while still marking the
  setting optional in schemas. The function is now its default.
- Fixed `#[serde(with)]` and `#[serde(deserialize_with)]` on a setting being silently dropped from
  the partial, which then used the type's default encoding. These now panic, unless the partial is
  given its own with `#[setting(partial(serde(...)))]`, as the partial holds an `Option`.
- Fixed `Default` of an enum whose default variant holds a nested config skipping that config's
  default values.
- Fixed `#[setting(required)]` on a variant holding values of different types failing to compile.
- Fixed the validation path of a flattened nested config naming the field that holds it, which isn't
  in the input, rather than the settings as they're written.
- Fixed a wrapper around `Path`, `OsStr`, or `CStr`, like `Box<Path>`, being stripped from the
  partial, which left an unsized type.
- Fixed a string literal default converting into the innermost type of a setting, rather than the
  type it's written as, such as `str` for `Box<str>`.
- Fixed the partial's schema name ignoring a container `rename`.
- Fixed fully qualified paths, like `std::sync::Arc<String>` or
  `std::collections::BTreeMap<String, Child>`, failing to compile without a `use`.
- Fixed `validate::in_range` being documented as non-inclusive, as it includes both bounds.

##### Schema

- Fixed a suffixed integer default, like `#[setting(default = 5u8)]`, failing to compile with the
  `schema` feature.
- Fixed `Box`, `Rc`, `Arc`, `Cow`, `&T`, and `&mut T` not forwarding the name of the type they hold,
  which inlined a named type rather than referencing it, and overflowed the stack for a recursive
  type.
- Fixed an internally tagged variant that holds a named type losing its tag, and adding the tag to
  that type's own definition when it was registered there first.
- Fixed `Option<T>` reporting the default of `T`, such as an enum's default variant, when the
  setting itself has none.
- Fixed a `default` on one setting changing the default of its named type for every other setting.
- Fixed a field that serde never deserializes, with `skip_deserializing`, or such a variant, being
  included in schemas.
- Fixed `JsonSchemaRenderer` referencing the root type with a definition that doesn't exist, which
  is now `#`.
- Fixed `JsonSchemaRenderer` rendering a flattened struct as `additionalProperties`, rather than
  merging its properties.
- Fixed `JsonSchemaRenderer` rendering the keys of a map with non-string keys, like
  `HashMap<u32, _>`, as numbers, which no JSON key is. They're now strings with a pattern.
- Fixed `JsonSchemaRenderer` rejecting `null` for an unknown value, like `serde_json::Value`.
- Fixed `JsonSchemaRenderer` panicking on a NaN or infinite default.
- Fixed `TypeScriptRenderer` emitting a property or enum member name that isn't an identifier, like
  `kebab-case`, without quotes, and not escaping strings.
- Fixed `TypeScriptRenderer` declaring a flattened field and the base type of its struct with the
  same name, when the field is named `base`.
- Fixed `TomlTemplateRenderer` rendering an optional nested struct inline rather than as a table,
  and rendering `null`, which TOML doesn't have.
- Fixed `YamlTemplateRenderer` rendering a struct variant of a union, like an adjacently tagged
  enum, on the same line as its key.
- Fixed the template renderers not escaping strings.
- Fixed `JsonTemplateRenderer` and `JsoncTemplateRenderer` leaving a trailing comma when the last
  field is hidden or flattened, and panicking on an empty struct.
- Fixed the schemas of `chrono::Duration`, `NaiveDateTime`, `NaiveTime`, `rust_decimal::Decimal`,
  `indexmap::IndexSet`, and the `Number` types of `serde_json`, `serde_yaml`, and `serde_norway` to
  match what serde accepts.
- Fixed `#[setting(nested)]` on a map with an explicit hasher, like `HashMap<String, Child, S>`,
  treating the hasher as the nested config.

## 0.20.12

#### 🚀 Updates

- Added support for literal unions, a setting that accepts a few named values or a value of another
  type, like `"local" | "remote" | boolean`. Mark the variants that hold a value with
  `#[serde(untagged)]`, and leave the enum itself tagged.
  - A `Config` enum written this way lists the named values it expected when nothing matches, such
    as `- expected one of "local", "remote", found "qux"`, instead of serde's "data did not match
    any variant".
  - `ConfigEnum` now supports untagged tuple variants, which `FromStr` parses with the inner type's
    own `FromStr` after every named value, so the setting can be read from an environment variable.
- Updated `#[setting(default)]` on an enum variant that holds a single value to accept that value,
  like `#[setting(default = true)]`, which marks the variant as the default and is what it holds. It
  accepts anything a setting's `default` does, including a handler function, and a literal is
  recorded as the default in schemas.
  - Previously a value only marked the variant, which held the default of its type, so
    `#[setting(default = true)] Enabled(bool)` now defaults to `Enabled(true)`, not
    `Enabled(false)`. A unit variant still takes a boolean.

#### 🐞 Fixes

- Fixed a nested setting holding collections of collections, like `HashMap<String, Vec<T>>`, failing
  to compile when validating. Every collection now extends the path an item is reported at, such as
  `groups.name[0]`.
- Fixed an untagged enum attempting to deserialize a variant marked `skip` or `skip_deserializing`.
- Fixed the TypeScript renderer dropping the doc comment and deprecation of a type exported as an
  alias, like a union.
- Fixed a union whose default is a unit variant, like `#[setting(default)]` on a unit variant of a
  `Config` enum, reporting no default in TypeScript, JSON schemas, and API docs.
  - JSON schemas now use the default variant of a union, rather than the first variant with a
    default of its own.

## 0.20.11

#### 🚀 Updates

- Updated the error for an untagged enum that matches none of its variants, which lists why each
  variant failed, to be easier to read.
  - A nested untagged enum lists its variants indented beneath the variant that holds it, rather
    than alongside the outer enum's own.
  - A variant's error starts with the path to the setting that failed within it, such as
    `- Remote: port: expected a 16-bit unsigned integer, found "abc"`.
  - A found value is shown as written, so a number reads `1` rather than `1u64`, and a map or list
    reads `a map` or `a sequence` rather than repeating the whole input for every variant.

## 0.20.10

#### 🚀 Updates

- Updated `#[setting(required)]` to support any struct setting, not just those wrapped in `Option`.
  A required setting has no default value, so loading fails with "this setting is required" when no
  source or environment variable provides it, instead of falling back to `Default::default()`.
  - A required setting is never marked optional in a schema, even when the container declares
    `#[serde(default)]`.
  - Combining `required` with `default`, or with a nested config that isn't wrapped in `Option`, now
    panics, as the setting would always have a value.

#### 🐞 Fixes

- Fixed `#[config(partial(...))]` and `#[setting(partial(...))]` panicking with a duplicate field
  error when repeated, either within one attribute or across several. Every occurrence is now
  forwarded to the partial, in the order declared.
- Fixed the required settings of a nested config going unchecked when no source provided the nested
  config at all, and it declared no default values of its own.

## 0.20.9

#### 🚀 Updates

- Updated `PklSchemaRenderer` to type lists and maps as Pkl's amendable `Listing` and `Mapping`
  only, as Pkl recommends for configuration data, instead of a union that also accepted `List`,
  `Set`, and `Map`. A config that assigns an eager value, such as `tags = List("a") + shared`, has
  to convert it with `toListing()` or `toMapping()`.
- Updated `PklSchemaRenderer` to declare an enum's type alias in each module that uses it, so that
  it's referenced as `Name` rather than `Name.Name`, and to no longer write a module for it. An
  alias keeps a module of its own when it was added to the generator itself, or when no module can
  declare it, such as one that declares classes and is used by more than one module.
- Updated `PklSchemaRenderer` to render a `@since` line in a doc comment as a `@Since` annotation,
  and a `@deprecated` line as a `@Deprecated` annotation, unless the type is deprecated already.
- Updated `ApiDocsRenderer` to render the lines of a doc comment that start with `@`, such as
  `@since 1.2.0`, as tags rather than as part of the description, index, or summary.
  - Added `ApiDocsTag::Since` for a `@since` tag, and `ApiDocsTag::Custom` for any other, such as
    `@experimental`, labelled by its name. A `@deprecated` tag is an `ApiDocsTag::Deprecated`.
  - Added `ApiDocsTag::value`, the text a tag carries, which the default tags renderer shows in
    parentheses after the label.
  - Changed `ApiDocsTag::label` to return a `Cow<str>`, as a custom tag's label is derived from its
    name.
- Updated `TypeScriptRenderer` to move the tags of a doc comment after its description, alongside
  the tags it derives from the type, such as `@default`, and to only keep a `@deprecated` tag when
  the type isn't deprecated already.

## 0.20.8

#### 🐞 Fixes

- Fixed a `null` within a nested variant of an untagged enum failing to deserialize, even for an
  `Option`. The variant's content is buffered to try each variant, which kept a `null` as a unit
  value rather than none.

## 0.20.7

#### 🚀 Updates

- Added a `PklSchemaRenderer`, behind the `renderer_pkl_schema` feature, that renders a Pkl module
  for every struct and enum, which a Pkl config can amend to be type checked. A struct's module
  declares its fields as properties, while an enum's module declares a type alias, and Rust types
  are converted to their Pkl counterparts, such as `u16` to `UInt16`, `Vec<T>` to a list, and
  `Duration` to `Duration`, with constraints rendered as type constraints. A struct that flattens
  another extends that struct's module, or amends it when it declares nothing else.
  `PklSchemaRenderer::generate_all` writes every module into a directory, and the
  `mark_struct_fields_required` option renders every property as nullable, so that a config only
  outputs the settings it sets.
  - Lists and maps accept both of Pkl's types, such as `*Listing<T> | List<T> | Set<T>`, so that a
    config can amend them or assign an eager value, like `List("a") + shared`.
  - A struct that collects other settings through a flattened map is typed as `Dynamic` wherever
    it's used, and its module is declared `open`, so that a config can extend it to declare them.
  - An alias is declared as a `hidden` property that its setting falls back to.
  - A struct that's deserialized in full, rather than as a partial, keeps its declared types, as it
    can't take null for a field that isn't an `Option`.
- When the header of a `PklTemplateRenderer` amends or extends a module, lists and maps amend their
  declared values instead, so that a template can amend the modules of `PklSchemaRenderer`.

#### 🐞 Fixes

- Fixed `PklTemplateRenderer` rendering Pkl that couldn't be evaluated. The module is no longer
  wrapped in braces, comments use `//`, list items are created with `new`, lists and maps use
  `new Listing {}` and `new Mapping {}`, property names are quoted when they aren't identifiers, and
  strings are escaped. Floats keep their fraction, 2-tuples render as a `Pair`, and a `Duration` as
  `0.s`. A commented out field comments out every line of its value, and the header is always
  included, so that it can hold an `amends` clause.

## 0.20.6

#### 🚀 Updates

- Added an `ApiDocsOptions.file_extension` option, which sets the extension of each page written by
  `ApiDocsRenderer::generate_all`. Defaults to `md`.

## 0.20.5

#### 🚀 Updates

- Restored `#[config(env_prefix)]` keys in `SchemaField.env_var` and `Config::settings()`, so they
  appear again as `@env` annotations in generated templates and TypeScript. The key is the
  container's own prefix joined to the setting name. A setting that never reads the environment,
  like a collection without `parse_env`, reports no key.
- Changed `#[setting(nested, env_prefix)]` to add a prefix instead of replacing the child's own.
  This allows both environment variables to work together.

#### 🐞 Fixes

- Fixed `#[serde(default = "func")]` not being parsed correctly.

## 0.20.4

#### 🚀 Updates

- Added an `ApiDocsRenderer`, behind the `renderer_api_docs` feature, that renders a markdown API
  documentation page for a type. An index summarizes every property or variant, each is then
  described with tags, its comment, and a table of type information, and types referenced from the
  page are linked to their own pages. The `render_tags`, `render_description`, `render_link`, and
  `render_anchor` options take functions that customize how tags, descriptions, links, and section
  fragments are rendered, `frontmatter` adds entries to each page's frontmatter, and `enum_format`
  can render a unit enum's variants as one table. `ApiDocsRenderer::generate_all` writes a page for
  every type in a generator into a directory, along with an index page.
- Added `UnionType.variants_names`, which a union derived from an enum fills with the name of each
  variant, by position in `variants_types`. Read it through `UnionType::get_variant_name()`.
- Re-adding a type to `SchemaGenerator` now moves it to the end, so that a type nested by an earlier
  one can still become the root of a single-document render.

#### ⚙️ Internal

- Updated dependencies.

## 0.20.3

#### ⚙️ Internal

- Updated dependencies.

## 0.20.2

#### 🐞 Fixes

- Fixed partial fields inheriting the setting's visibility. They are always `pub` now, as a
  `pub(crate)` setting made the partial unusable from another crate, including through
  `..Default::default()`. The partial type still inherits the container's visibility.

## 0.20.1

#### 🐞 Fixes

- Fixed a `#[serde(skip_serializing_if)]` on a field being applied to the partial, where the field
  is an `Option` and the predicate could never typecheck. It is now left for the full type, while
  `#[setting(skip_serializing_if)]` still applies to the partial.
- Fixed a container `#[serde(default)]` not marking its fields as optional in the schema. A
  TypeScript property that should have been `name?:` was rendered as `name:`.
- Fixed doc comments being collapsed onto a single line in 0.20.0. They keep the line structure they
  were written with, which renderers rely on for markdown lists and paragraph breaks.

## 0.20.0

This is a major release that has been in development for over a year. The macro layer has been
rewritten from the ground up, utilizing new patterns to improve maintainability and extendability,
while the schema types have been updated to be more flexible and composable.

#### 💥 Breaking

##### Config

- Structs will no longer default to `camelCase` field name casing.
- Enums will no longer default to `kebab-case` variant name casing.
- Removed `#[config(serde(...))]` on containers. Use `#[serde(...)]` directly instead.
- Removed `#[variant(value)]` on enum variants. Use `#[variant(rename)]` instead, which does the
  same thing.
- Removed the `tracing` Cargo feature, which wrapped generated code in `#[tracing::instrument]`. The
  loader is still instrumented; only the derive output no longer is.
- Replaced `reqwest` with `ureq` for the `url` feature. `ureq` is blocking but builds no runtime of
  its own, so loading a URL from inside an async runtime now blocks the thread instead of panicking.
  `ConfigError::ReadUrlFailed` carries a `ureq::Error` instead of a `reqwest::Error`.
- Changed a non-2xx response to a URL source into a `ConfigError::ReadUrlFailed`. It previously
  passed the response body to the parser, so a 404 page surfaced as a parse error.
- Changed doc comments to render as a single flowing paragraph instead of one line per source line.
  Markdown list items are still kept on their own line.
- Changed `#[setting(env_prefix)]` keys to no longer appear as `@env` annotations in generated
  templates. A derived key depends on the prefix in effect at runtime, which a parent's
  `#[setting(nested, env_prefix)]` can override, so it isn't known when the schema is built.
  Explicit `#[setting(env)]` keys are unaffected.

##### Schema

- Updated `schemars` to v1, which replaces its typed schema model with plain JSON. This reshapes
  `JsonSchemaOptions`:
  - `visitors: Vec<Box<dyn GenVisitor>>` is now `transforms: Vec<Box<dyn GenTransform>>`.
  - `option_nullable` and `option_add_null_type` were removed. Schemars no longer has them, and this
    renderer never read them.
  - `definitions_path` keeps its meaning as the `$ref` prefix, and is no longer inherited from
    schemars, whose field of that name is now a JSON pointer.
  - `JsonSchemaRenderer` implements `SchemaRenderer<schemars::Schema>` rather than
    `SchemaRenderer<schemars::schema::Schema>`.
- Changed a `$ref` with no sibling keys to render on its own, instead of inside a single-element
  `allOf`. The two are equivalent, and a `$ref` that does have siblings is still wrapped.
- Changed `SchemaType::Reference` from a newtype into a struct variant. Serde is unable to
  internally tag a newtype whose value isn't a map, so any schema containing a reference (which is
  how cycles are represented) previously failed to serialize.

  ```rust
  // Before
  SchemaType::Reference("Name".into())

  // After
  SchemaType::Reference { name: "Name".into(), partial: false }
  // Or
  Schema::reference("Name")
  ```

- Changed `StructType.fields` from a `BTreeMap` to an `IndexMap`, so the schema preserves the order
  fields were declared in. Generators still render alphabetically, via
  `StructType::sorted_fields()`.
- Changed `ArrayType.contains` from `Option<bool>` to `Option<Box<Schema>>`. It's now the JSON
  Schema `contains` subschema, and applies alongside `items_type` instead of reinterpreting it.
- Changed `SchemaType::add_field` and `SchemaType::set_default` to return a `bool` indicating
  whether the operation applied. They previously did nothing when the type couldn't hold the value.
- Removed `Deref`/`DerefMut` for `Schema` and `SchemaBuilder`. `Schema` now forwards the
  `SchemaType` accessors directly (`get_default`, `set_default`, `add_field`, `is_null`,
  `is_nullable`, `is_reference`, `is_struct`); reach for `schema.ty` for anything else.
- Removed `ArrayType.max_contains` and `ArrayType.min_contains`, which no renderer could emit.
- Removed `FloatType.name`, which was never rendered and duplicated `Schema.name`.
- Removed `LiteralType.format`, which was never rendered.
- Updated `Duration` and `SystemTime` to model as structs instead of strings. Serde encodes them as
  `{ secs, nanos }` and `{ secs_since_epoch, nanos_since_epoch }`, so the previous string schemas
  rejected valid documents.
- Updated `Schema.nullable` to serialize when true, instead of always being skipped.

#### 🚀 Updates

##### Config

- Added support for unnamed tuple and newtype structs. Unnamed fields within the struct support
  `#[setting]`.
- Added support for `#[setting(nested = NestedConfig)]` on struct fields and enum variants, where
  the nested config name can be explicitly defined if we fail to detect it. This is useful for
  extremely complex/composed types.
- Added support for `#[setting(transform)]` on enum variants.
- Added support for env prefixes at the field level when the field is also nested. This will
  override the env prefix defined on the nested container:
  `#[setting(nested, env_prefix = "OVERRIDE_")]`.
- Updated `#[setting(extend)]` settings to support `Option` wrapped values.
- Updated the methods of `PartialConfig` to all have a default implementation. This helps to greatly
  reduce the amount of macro generated code.
- Added generics support to `#[derive(Config)]` and `#[derive(ConfigEnum)]`, which previously only
  worked on `#[derive(Schematic)]`. Type arguments are carried into the partial type and every
  generated implementation, and a generic type's schema name appends them, so `Wrapper<String>` and
  `Wrapper<usize>` no longer collide.
  - Bounds are not inferred. A generic `Config` needs
    `Clone + Default + DeserializeOwned + Schematic + Serialize` on its type parameters, since
    `PartialConfig` requires them.
- Added support for `#[setting(parse_env)]` alongside a container `env_prefix`. It previously
  required an explicit `#[setting(env)]` and panicked at derive time otherwise.
- Added support for `#[deprecated(since = "...", note = "...")]`, whose note is now used as the
  deprecation message. Only `#[deprecated]` and `#[deprecated = "..."]` were recognized before.
- Added support for struct literals and paths that name a value in `#[setting(default)]`, so an enum
  variant or constant can be written directly: `#[setting(default = LevelFilter::Debug)]`. A path
  whose last segment starts uppercase is a value, and one starting lowercase is still a handler
  function to call. ([#173](https://github.com/moonrepo/schematic/issues/173))
- Added a `validate::uuid` function, which validates a string is a UUID in the canonical hyphenated
  form. It checks the shape only, so the nil UUID and unknown versions are both accepted, and it
  needs no Cargo feature. ([#156](https://github.com/moonrepo/schematic/issues/156))
- Improved the parse, handling, and validation of container and field attributes.
- Updated `#[config(before_parse)]` on `ConfigEnum` to accept every case that `rename_all` does,
  instead of only `lowercase` and `UPPERCASE`. Incoming values are normalized before being matched,
  so `very_high`, `VeryHigh`, and `VERY HIGH` can all resolve to the same variant.

##### Serde

- Added support for explicit deserialize and serialize renaming on containers and fields:
  `#[serde(rename(deserialize = "de_name", serialize = "ser_name"))]`.
- Added support for `skip_serializing_if` on fields.
- Updated `alias` to support multiple aliases: `#[serde(alias = "alias1", alias = "alias2")]`

##### Schema

- Added `Schema::reference()`, to go with the constructors for the other types.
- Added `EnumType::get_default()` and `EnumType::set_default()`, which resolve `default_index`
  against whichever list it indexes.
- Added `StructType::sorted_fields()`, which renderers use to keep generated output alphabetical.
- Added `schema_name_of()`, which resolves the schema name of a type, for composing the name of a
  generic type from its arguments. Types without a name of their own fall back to their Rust type
  name, so instantiations over primitives still resolve distinctly.
- Added `Schematic` implementations for `[T]`, `VecDeque`, `LinkedList`, `BinaryHeap`, `IpAddr`,
  `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `Range`, and `RangeInclusive`.
- Added `Schematic` implementations for the `NonZero` integers. The unsigned ones carry a `min` of
  1; signed ones can't express "not zero" as a bound, so they stay unconstrained.
- Added a `Schematic` implementation for `ron::Value`, behind the existing `serde_ron` feature,
  which until now enabled a dependency but no implementations.
- Updated `Box`, `Rc`, and `Arc` to accept unsized inner types, so `Box<str>`, `Arc<str>` and
  `Box<[T]>` can now build a schema. This is required for partial configs, which keep the wrapper
  when the inner type is unsized.
- Updated `SchemaBuilder::generate`, `build_root`, `infer`, `infer_as_nested`, and
  `infer_with_default` to accept unsized types.
- Updated `SchemaGenerator::add` to panic when two types claim the same `schema_name`. Schemas are
  keyed by name, so one would previously be dropped and every reference to it resolved to the other.

#### 🐞 Fixes

##### Config

- Fixed validators being unable to accept a borrowed form of the setting. A `String` setting now
  reaches a `&str` validator and a `Vec<T>` a `&[T]` one, which built-ins like
  `validate::extends_string` and `validate::extends_list` rely on.
- Fixed nested configs in a map keyed by anything other than `String` failing to compile.
- Fixed nested configs wrapped in an `Option` inside a collection, such as `Vec<Option<Config>>`,
  not being validated.
- Fixed adjacently tagged unit variants declaring a `content` field in their schema. Serde emits
  only the tag for a unit variant.
- Fixed the schema of externally and internally tagged unit variants. An externally tagged unit is a
  bare string, and an internally tagged one is an object holding just the tag.
- Fixed the partial schema of a tagged enum marking the tag itself as nullable and optional, which
  claimed that a variant with a missing or null tag was valid.
- Fixed a block doc comment (`/** ... */`) keeping its leading `*` continuation markers, which
  rendered them as stray markdown list items.
- Fixed the `config` feature failing to compile without `env`.
- Fixed the `url` feature being unable to request any HTTPS URL. `reqwest` was declared without a
  TLS backend, so it only worked in this repository, where a dev-dependency happened to enable one.
  `ureq` enables rustls by default.
- Fixed the `type_regex` and `type_semver` features failing to compile alongside `config` without
  `schema`. Their `Schematic` implementations are now gated, so the setting types themselves no
  longer require the schema layer.

##### Schema

- Fixed the `serde` feature not enabling `indexmap/serde`, which made `schematic_types` fail to
  compile on its own.
- Fixed `SchemaType::set_default` doing nothing for unions and enums, which silently dropped the
  default of every `Option` wrapped setting from the generated schema.
- Fixed `EnumType` resolving `default_index` against `values` instead of `variants`. The two differ
  in length when a variant carries no literal value, so the default could be lost or point
  elsewhere.
- Fixed `EnumType::from_schemas` panicking without an explanation when a variant schema had no name.
- Fixed `Schema::partialize` not recursing into tuples, and not marking references, which made a
  recursive nested config render a `$ref` to a type that was never generated.
- Fixed `Schema::nullify` not detecting an already nullable type, which double wrapped named unions
  and left the method non-idempotent.
- Fixed `Schema.nullable` never being set when inferring an `Option`, and never surviving a
  serialization round trip.
- Fixed `Schema::get_nonnull_schema` not resolving nested unions, so a union of nothing but nulls
  was returned as if it were non-null.
- Fixed `LiteralValue` comparing unequal to itself when holding a `NaN` float.

#### ⚙️ Internal

- Moved the derive implementation into a new `schematic_core` crate. `schematic_macros` is now a
  thin proc-macro shell over it, and every derive shares one code path.
- Changed the signatures of `internal::ValidateManager`. `check` and `check_variant` take the value
  by move and an opaque callable instead of a boxed `Validator`, and `nested_list`/`nested_map` take
  items as `Option`s. These are `#[doc(hidden)]` and only called by generated code.
- Updated `syn` to v3.
- Updated `darling` to v0.24.
- Updated `pkl` to v0.8.
- Updated `garde` (validation) to v0.23.
- Updated Rust to v1.98.
- Updated dependencies.

## 0.19.7

#### ⚙️ Internal

- Updated `toml` to v1.

## 0.19.6

#### 🚀 Updates

- Implement `Schematic` for `Cow`.

## 0.19.5

#### 🚀 Updates

- Added simple generics support to `#[derive(Schematic)]`.

## 0.19.4

#### 🐞 Fixes

- Fixed an incorrect double nested object for flattened fields.

## 0.19.3

#### 🚀 Updates

- Added `#[serde(flatten)]` support to schema generation.
  - Added `SchemaField.flatten` field.
  - Updated `JsonSchemaRenderer` to render flattened fields as `additionalProperties`.
  - Updated `TypeScriptRenderer` to render flattened fields as index signatures & intersection
    types.
  - Updated `TemplateRenderer`s to skip rendering flattened fields.
- Updated `#[serde(untagged)]` enums to render better error messages based on the variant types.

## 0.19.2

#### ⚙️ Internal

- Updated `reqwest` to v0.13.
- Updated `rpkl` to v0.7.
- Updated dependencies.

## 0.19.1

#### 🚀 Updates

- Updated enums/unions in templates to render the first item by default, instead of null.

## 0.19.0

#### 💥 Breaking

This release changes how formats work. Instead of using the `Format` enum, formats now implement the
`SourceFormat` trait. This allows for custom formats to be created and used with the `ConfigLoader`.

- Updated `ConfigLoader::new()` to auto-register formats based on enabled features. Use
  `ConfigLoader::default()` to create a loader without formats.
- Updated `ConfigLoader#code()` to require a file name/path as the 2nd argument, instead of the
  `Format` enum. The file extension will be used to determine the format.
- Reworked the `Source` enum heavily.
- Renamed the `extract_ext` function to `extract_file_ext`, and updated it to not include the
  leading `.`.
- Replaced `serde_yaml` with `serde_norway` for YAML parsing. This is due to `serde_yaml` being
  unmaintained.
- Removed the `Format` enum.
- Removed the `yml` feature, use `yaml` instead.
- Removed the `is_source_format` function.

#### 🚀 Updates

- Added `.jsonc` support.
- Added a `SourceFormat` trait, with built-in formats available at `schematic::config::formats`.
- Added a `ConfigLoader#add_format()` method.
- Added a `extract_file_name` function.
- Added `TemplateOptions.custom_values` for specifying custom values for specific fields in a
  template.
- Added `TemplateOptions.only_fields` to only render specific fields in a template.
- Added options to `PklFormat`, allowing custom readers to be defined.

#### ⚙️ Internal

- Updated to Rust v1.91.
- Updated `rpkl` to v0.6.
- Updated `ron` to v0.12.
- Updated dependencies.

## 0.18.15

#### 🚀 Updates

- Added `@values` tag to YAML renderer showing all possible enum values.

## 0.18.14

#### 🐞 Fixes

- Fixed an issue where source URLs that contain a query string would not be parsed.

## 0.18.13

#### 🐞 Fixes

- Fixed a description issue when building the schema.
- Fixed `extends` validation not supporting query strings in the a URL.

## 0.18.12

#### 🚀 Updates

- Added `SchemaField.aliases` property.
- Added aliases support to JSONSchema and TypeScript renderers.
  - Added an `exclude_aliases` option to disable inclusion.
- Added a `VersionSetting` type that wraps `semver::Version` and implements additional traits so
  that it can be used in configs.
  - Requires the `type_semver` feature.
  - Default implementation uses `0.0.0`.

#### ⚙️ Internal

- Updated dependencies.

## 0.18.11

#### 🚀 Updates

- Added a `RegexSetting` type that wraps `regex::Regex` and implements additional traits so that it
  can be used in configs.
  - Requires the `type_regex` feature.
  - Default implementation uses `.` (match all) pattern.

## 0.18.10

#### ⚙️ Internal

- Updated to Rust v1.88.
- Updated dependencies.

## 0.18.9

#### 🚀 Updates

- Added RON support (`.ron` files) behind the `ron` feature.
- Added `type_uuid` feature for UUID schema support.

## 0.18.8

#### 🚀 Updates

- Added `#[config(partial())]` to containers, allow derives to be set and applied to the generated
  partial configs.

## 0.18.7

#### 🐞 Fixes

- Fixed an issue where nested optional configs (`setting: Option<Config>`) would not be marked as
  some when an applicable environment variable is set.

## 0.18.6

#### 🚀 Updates

- Added `Display` to all schema types, so that TypeScript-like type strings can be generated.

#### ⚙️ Internal

- Updated dependencies.

## 0.18.5

#### ⚙️ Internal

- Updated dependencies.

## 0.18.4

#### ⚙️ Internal

- Updated dependencies.

## 0.18.3

#### 🚀 Updates

- Support parsing files with a byte-order mark (BOM).

#### ⚙️ Internal

- Updated to Rust v1.86.

## 0.18.2

#### ⚙️ Internal

- Updated dependencies.

## 0.18.1

#### 🚀 Updates

- Added `#[setting(transform)]`, which allows defined values to be transformed before being
  finalized.
- Added support for `#[setting(default)]` to `Option`al settings.

#### ⚙️ Internal

- Updated dependencies.

## 0.18.0

#### 🚀 Updates

- Updated to Rust v1.85 and 2024 edition.

#### 🐞 Fixes

- Fixed an issue where importing `Result` would break our generated macro code.

#### ⚙️ Internal

- Updated dependencies.

## 0.17.11

#### 🚀 Updates

- When using the `pkl` format, we now check for the `pkl` binary, and error if not found.

## 0.17.10

#### 🚀 Updates

- Added `yml` and `serde_yml` features, which uses `serde_yml` for parsing instead of `serde_yaml`,
  as the latter has been deprecated for sometime.

#### ⚙️ Internal

- Updated `garde` (validation) to v0.22.
- Updated dependencies.

## 0.17.9

#### 🚀 Updates

- Added `ConfigSetting.nested` to recursively include nested settings.

## 0.17.8

#### 🚀 Updates

- Added `Config::settings()`, which returns basic metadata about settings on the config.

#### 🐞 Fixes

- Fixed an issue where TypeScript imports weren't sorted and the order would randomize.

#### ⚙️ Internal

- Updated `garde` (validation) to v0.21.
- Updated dependencies.

## 0.17.7

#### 🐞 Fixes

- Fixed more template rendering issues.

#### ⚙️ Internal

- Updated dependencies.
- Updated Rust to v1.83 (for development).

## 0.17.6

#### 🐞 Fixes

- Fixed an issue where the YAML template rendered wouldn't nest fields correctly.

#### ⚙️ Internal

- Updated dependencies.
- Updated Rust to v1.82 (for development).

## 0.17.5

#### 🐞 Fixes

- Bubble up Pkl error when applicable.

## 0.17.4

#### 🚀 Updates

- Added support for `#[serde(deny_unknown_fields)]` to struct and enum containers.
- Added support for `#[serde(rename_all_fields)]` to enum containers.
- Added support for `#[serde(untagged)]` to enum variants.

#### ⚙️ Internal

- Updated dependencies.

## 0.17.3

#### 🐞 Fixes

- More serde optimizations and fixes.

## 0.17.2

#### 🚀 Updates

- Updated `Schema`, `SchemaField`, and `SchemaType` to implement `Schematic`. Right now they just
  default to "unknown" shapes, but was added so that composition doesn't error.

#### ⚙️ Internal

- Updated dependencies.

## 0.17.1

#### 🐞 Fixes

- Fixed some issues around serializing the schemas.

## 0.17.0

#### 💥 Breaking

##### Config

- Refactored the internals of how merge/validation errors work.
- Removed `Config::META` and `ConfigError::META`. Use `Schematic::schema_name()` instead.
- Removed `url` as a default Cargo feature.
- Removed `type_serde_*` Cargo features (are now enabled when the format is enabled).
- Renamed `valid_*` Cargo features to `validate_*`.
- Renamed some error enum variants.

##### Schema

- Updated `SchemaRenderer::render` to receive an owned copy of the schemas.
- Removed references from `SchemaRenderer::render`. Use `schemas` keys instead.
- Removed generics from `SchemaGenerator` and `SchemaRenderer`.

```rust
// Before
fn render(
  &mut self,
  schemas: &'gen IndexMap<String, Schema>,
  references: &'gen HashSet<String>,
) -> RenderResult;

// After
fn render(&mut self, schemas: IndexMap<String, Schema>) -> RenderResult;
```

#### 🚀 Updates

- Added experimental support for the [Pkl configuration language](https://pkl-lang.org/) (`.pkl`
  files).
  - There are caveats to using Pkl, please refer to the docs.
- Added a `pkl` Cargo feature to enable the Pkl format.
- Added a `env` Cargo feature for toggling environment variable functionality. Enabled by default.
- Added a `extends` Cargo feature for config extending functionality. Enabled by default.
- Added a `validate` Cargo feature for toggling validation functionality. Enabled by default.
- Added a `schema_serde` Cargo feature for allowing the `Schema` to be serialized.
- Reworked how parser and validator errors are rendered in the terminal.

#### ⚙️ Internal

- Added an MSRV requirement for v1.71.1.
- Updated Rust to v1.80 (for development).

## 0.16.6

#### 🚀 Updates

- We now track `#[deprecated]` on containers.
- TypeScript
  - When rendering a struct field that has an enum type, we'll include a `@type` doc tag for all
    variants.
  - Deprecated structs (interfaces) and enums will now contain `@deprecated` on the container.

#### ⚙️ Internal

- Updated `garde` (validation) to v0.20.
- Updated dependencies.

## 0.16.5

#### ⚙️ Internal

- Updated `garde` (validation) to v0.19.
- Updated dependencies.

## 0.16.4

#### 🚀 Updates

- Updated settings with `#[setting(default)]` or `#[serde(default)]` to be considered an "optional
  field" in the context of JSON schemas and TypeScript types.

## 0.16.3

#### 🐞 Fixes

- Fixed partial containers missing their comments.

## 0.16.2

#### 🚀 Updates

- Brought back the concept of `SchemaField`, as it solved some edge cases related to structs.

#### 🐞 Fixes

- Fixed missing container comments.

## 0.16.1

#### 🚀 Updates

- Added support for tuple based structs (newtypes).

## 0.16.0

#### 💥 Breaking

In preparation for v1, we've made a bunch of breaking changes. For the most part this is transparent
if using the macros, otherwise you'll need to update your schema implementations.

- Rewrote the `Schematic` trait (and indirectly the `Config` and `ConfigEnum` traits) from the
  ground up. The new API uses a builder pattern to construct the schema. This allows for all types
  to support names, descriptions, references, and more metadata. It also helps to avoid circular
  references.

  ```rust
  // Before
  impl Schematic for T {
    fn generate_schema() -> schematic::SchemaType {
      // Create the schema type
    }
  }

  // After
  impl Schematic for T {
    fn schema_name() -> Option<String> {
      None // Required for non-primitives
    }

    fn build_schema(mut schema: schematic::SchemaBuilder) -> schematic::Schema {
      // Build the schema
      schema.build()
    }
  }
  ```

- Updated renderers with lifetimes, so that data from the generator can be borrowed correctly. If
  you're using the built-in renderers, everything should continue to work correctly.

  ```rust
  // Before
  impl SchemaRenderer<O> for T {
    fn render(
        &mut self,
        schemas: &IndexMap<String, Schema>,
        references: &HashSet<String>,
    ) -> RenderResult<O> {
      //
    }
  }

  // After
  impl<'gen> SchemaRenderer<'gen, O> for T<'gen> {
    fn render(
        &mut self,
        schemas: &'gen IndexMap<String, Schema>,
        references: &'gen HashSet<String>,
    ) -> RenderResult<O> {
      //
    }
  }
  ```

- Updated renderer methods to receive the schema as an immutable referenced argument. The schemas
  contains the name, description, and more.

  ```rust
  // Before
  impl SchemaRenderer<O> for T {
    fn render(&mut self, array: &ArrayType) -> RenderResult<O> {
      //
    }
  }

  // After
  impl<'gen> SchemaRenderer<'gen, O> for T<'gen> {
    fn render(&mut self, array: &ArrayType, schema: &Schema) -> RenderResult<O> {
      //
    }
  }
  ```

- Updated default value functions (handlers) to return a `Result`. This now aligns with the other
  handler functions.

  ```rust
  // Before
  fn default_count(ctx: &Context) -> Option<usize> {
      Some(10)
  }

  // After
  fn default_count(ctx: &Context) -> Result<Option<usize>, HandlerError> {
      Ok(Some(10))
  }
  ```

- Updated all handler functions, excluding validators, to return a `HandlerError`.
- Removed `SchemaField` and merged its functionality into `Schema`.

#### 🚀 Updates

- Added a `property_format` option to the TypeScript renderer.
- Added a `tracing` feature flag, that will wrap generated config methods with
  `#[tracing::instrument]`.
- Updated the macros to support `Box` for `#[setting(nested)]` struct fields.
- Updated the macro generated code to use `Box` in many places to reduce the size of enums and
  structs.
- Updated non-path based field types (tuples, arrays, etc) to support `Option`.

## 0.15.2

#### ⚙️ Internal

- Updated dependencies.
- Updated Rust to v1.78 (for development).

## 0.15.1

#### 🐞 Fixes

- Switched unit-only enums with a fallback to use "any of" instead of "one of", as the latter causes
  validation issues.

## 0.15.0

#### 🐞 Fixes

- Fixed unit-only enums with a fallback variant generating the wrong JSON schema and TypeScript
  types.

#### ⚙️ Internal

- Updated dependencies.
  - reqwest v0.11 -> v0.12
  - rustls v0.21 -> v0.22
- Updated Rust to v1.77.2 (for development).

## 0.14.5

#### 🚀 Updates

- Added a basic `ParseError` that can be used when implementing custom parsing via `TryFrom`,
  `FromStr`, serde, etc.

## 0.14.4

#### ⚙️ Internal

- Updated dependencies.

## 0.14.3

#### 🚀 Updates

- Added a `markdown_descriptions` option to the JSON Schema renderer. This will include a
  `markdownDescription` field in the schema output, which can be used by VSCode and other tools.
  This is a non-standard feature.

## 0.14.2

#### 🐞 Fixes

- Fixed some issues around JSON Schema `title` generation.

## 0.14.1

#### 🚀 Updates

- Added new JSON Schema renderer options:
  - `allow_newlines_in_description` - Allows newlines in descriptions, otherwise strips them.
    Defaults to `false`.
  - `mark_struct_fields_required` - Mark all non-option struct fields as required. Defaults to
    `true` for backwards compatibility.
  - `set_field_name_as_title` - Sets the field's name as the `title` of each schema entry. Defaults
    to `false`.

#### ⚙️ Internal

- Updated to Rust v1.76.
- Updated dependencies.

## 0.14.0

#### 💥 Breaking

- Removed `type_version_spec` and `type_warpgate` features (use the `schematic` feature on those
  crates instead).
- Renamed renderer related features:
  - `json_schema` -> `renderer_json_schema`
  - `template` -> `renderer_template`
  - `typescript` -> `renderer_typescript`
- Added a 4th boolean argument to validator functions, which denotes whether its validating the
  final config, or a partial config. This arg can be used to differentiate between the 2, change
  logic, or avoid validating.

#### 🚀 Updates

- Added 4 new validator functions:
  - `min_bytes` and `max_bytes`
  - `min_chars` and `max_chars`

#### ⚙️ Internal

- Updated `garde` (validation) to v0.18.
- Updated `miette` to v7.

## 0.13.7

#### 🚀 Updates

- Added `#[setting(alias)]` support (which maps to serde).

## 0.13.6

#### ⚙️ Internal

- Updated dependencies.

## 0.13.5

#### 🚀 Updates

- Added `type_indexmap` feature, that implements schematic types for `indexmap` values.

## 0.13.4

#### 🚀 Updates

- Added `#[setting(required)]` support for `Option`al settings.

#### ⚙️ Internal

- Updated `garde` (validation) to v0.17.
- Updated `version_spec` to v0.2.
- Updated `warpgate` to v0.9.

## 0.13.3

#### 🚀 Updates

- Added `JsonTemplateRenderer`, `JsoncTemplateRenderer`, `TomlTemplateRenderer`, and
  `YamlTemplateRenderer` for distinctness.
- Added `TemplateOptions.expand_fields` for expanding arrays and objects with an example item.

#### 🐞 Fixes

- Fixed nested configs receiving an environment variable when `env_prefix` is set.
- Fixed an issue where comments with bold markdown syntax was being rendered incorrectly.
- Fixed trailing commas for JSON template format.

## 0.13.2

#### 🐞 Fixes

- Fixed a build failure when all features are disabled.

## 0.13.1

#### 🐞 Fixes

- Fixed an issue where environment variables for `SchemaField` weren't being populated from
  `env_prefix`.

## 0.13.0

#### 💥 Breaking

- Refactored schema APIs for better usability.
  - Updated `TypeScriptOptions.exclude_references` and `external_types` to a `Vec` instead of
    `HashSet`.
  - Updated `EnumType.variants` to `Vec<LiteralValue>` instead of `Vec<LiteralType>`.
  - Updated `ObjectType.required` and `StructType.required` to be wrapped in `Option`.
  - Updated `SchemaField.deprecated` to `Option<String>` instead of `bool`.
  - Updated `SchemaField.name` to `String` instead of `Option<String>`.

#### 🚀 Updates

- Added official documentation: https://moonrepo.github.io/schematic
- Added a new file template generator.
- Added constructor methods for schema types.
- Added `SchemaType::enumerable` method.
- Added `SchemaField.env_var` field.
- Added `EnumType.default_index` and `UnionType.default_index` fields.
- Updated `typescript` comment output to include `@deprecated` and `@envvar`.
- Reduced the amount of code that macros generate for the `Schematic` implementation.

#### ⚙️ Internal

- Updated to Rust v1.75.
- Updated dependencies.

## 0.12.12

#### 🚀 Updates

- Updated help text to also apply for parser errors.

## 0.12.11

#### 🚀 Updates

- Added `ConfigLoader.set_help` to customize help text for validation errors.

## 0.12.10

#### 🚀 Updates

- Added serde `skip_serializing` and `skip_deserializing` support.

## 0.12.9

#### 🚀 Updates

- Added serde `flatten` support.
- Added `type_serde_json`, `type_serde_toml`, and `type_serde_yaml` features, that implements
  schematic types for serde values.

#### 🐞 Fixes

- Updated json schema unknown/any type to be a union of all types, instead of null.

#### ⚙️ Internal

- Updated dependencies.

## 0.12.8

#### ⚙️ Internal

- Updated dependencies.

## 0.12.7

#### 🐞 Fixes

- Fixed comments not rendering for enums/structs when generating TypeScript declarations.

#### ⚙️ Internal

- Updated `garde` (validation) to v0.16.
- Updated dependencies.

## 0.12.6

#### 🐞 Fixes

- Fixed `rename` on containers not being respected on generated output.

## 0.12.5

#### 🐞 Fixes

- Fixed "lowercase" and "UPPERCASE" formats incorrectly applying casing.

## 0.12.4

#### 🐞 Fixes

- Fixed a missing module error based on feature changes.

## 0.12.3

#### 🚀 Updates

- Updated enums with all unit variants to use the `Enum` schema type, instead of the `Union` schema
  type. Enums that mix and match unit with other variants will to continue to use `Union`, and will
  respect serde tagging.

#### ⚙️ Internal

- Reworked dependencies and features so that some dependencies only enable when a feature is
  enabled.

## 0.12.2

#### 🚀 Updates

- Added an `exclude` attribute for `#[setting]` and `#[schema]` that excludes the field from the
  generated schema.
  - For `Schematic`, excludes from the schema.
  - For `Config`, excludes from the schema, but is still required for the partial config.

## 0.12.1

#### 🚀 Updates

- Added `type_rust_decimal` feature, that implements schematic types for the `rust_decimal` crate.
- Added a simple caching layer for caching URL requests.
  - Added `Cacher` trait.
  - Added `Loader::set_cacher()` method.

## 0.12.0

#### 💥 Breaking

- Removed `json` as a default feature. You must now enable the file formats you want.

#### 🚀 Updates

- Added a `Schematic` derive macro that only implements the `schematic::Schematic` trait.
- Added a `config` feature that enables configuration functionality. Can use
  `default-features = false` to only use schema functionality.

#### ⚙️ Internal

- Updated Rust to v1.73.

## 0.11.8

#### 🚀 Updates

- Added support for `f32` and `f64` types.
- Added `type_version_spec` feature, that implements schematic types for the `version_spec` crate.

#### ⚙️ Internal

- Removed `Eq` from partial types so that complex types can be used.

## 0.11.7

#### 🚀 Updates

- Moved `reqwest` usage behind a feature named `url`. This is enabled by default.

#### 🐞 Fixes

- Fixed an error where Rust would fail to compile if no features are enabled.

## 0.11.6

#### ⚙️ Internal

- Updated Rust to v1.72.
- Updated `garde` (validation) to v0.15.
- Updated `reqwest` to use `rustls-tls-native-roots` instead of `rustls-tls`.
- Updated dependencies.

## 0.11.5

#### 🚀 Updates

- Added `type_warpgate` feature, that implements schematic types for the `warpgate` crate.

## 0.11.4

#### 🐞 Fixes

- Fixes a bad release.

## 0.11.3

#### 🚀 Updates

- Added `type_semver` feature, that implements schematic types for the `semver` crate.
- Added basic `#[config]` support for `ConfigEnum`.
  - Supports `rename` and `rename_all` (matches serde).
  - Added `before_parse` which transforms the string value before parsing (`From`, `FromStr`, etc).
    Supports "lowercase" and "UPPERCASE".

#### 🐞 Fixes

- Fixed serde `rename` not working on `ConfigEnum`.

## 0.11.2

#### 🚀 Updates

- Added `type_relative_path` feature, that implements schematic types for the `relative-path` crate.
- Added `type_url` feature, that implements schematic types for the `url` crate.

## 0.11.1

#### ⚙️ Internal

- Updated Rust to v1.71.
- Updated `garde` (validation) to v0.14.
- Updated dependencies.

## 0.11.0

#### 🚀 Updates

- Added support for` #[derive(Config)]` on enums with unit/tuple variants (struct variants not
  supported).
  - This allows for nested partials and configs to be properly handled.
  - Derived enums also automatically generate accurate schemas.
- Added support for `#[config(serde(...))]` attribute (doesn't support everything, mainly enum
  tagging).
- Added support for `#[setting(validate)]` on nested fields (was previously an error).
- Updated primitive schema types to include the default value.
  - Renderers will now include the default when applicable.

#### 🐞 Fixes

- Fixed a handful of issues with schema generation and partial detection.
- Fixed an issue where multiline comments weren't parsed correctly.
- Fixed an issue with string formatting that would incorrectly handle digit characters.
- Fixed a missing title/description for union types.

## 0.10.1

#### 🐞 Fixes

- Added back `Eq` and `PartialEq` to partial configs.

## 0.10.0

#### 💥 Breaking

- Renamed `SettingPath` to `Path`.
- Renamed `Segment` to `PathSegment`.
- Updated `PartialConfig.default_values` and `env_values` to return `Result<Option<Self>>` instead
  of `Result<Self>`.

#### 🚀 Updates

- Added `Deserialize` to `Format`, `Layer`, and `Source`.
- Improved file system and HTTP error handling.
- Improved and cleaned up tracing logs.
- Generator
  - Updated JSON schema arrays to use `contains` when applicable.
- Schema
  - Added support for `chrono` types (behind the `type_chrono` feature).
  - Added support for `regex` types (behind the `type_regex` feature).

#### 🐞 Fixes

- Generator
  - Updated literal types in JSON schemas to use `const`.

## 0.9.4

#### 🚀 Updates

- Generator
  - Added description to struct types.
  - Updated structs to render `additionalProperties: false` for JSON schemas.

#### 🐞 Fixes

- Generator
  - Fixed string/number/float enum values not rendering for TypeScript types.
- Schema
  - Changed nullable schemas from "one of" to "any of" union types.
  - Fixed deeply nested partial values not being marked nullable.

## 0.9.3

#### 🚀 Updates

- Generator
  - Updated struct fields to be sorted alphabetically.
  - Added `disable_references`, `exclude_references`, `external_types`, and `indent_char` options to
    TypeScript.

#### 🐞 Fixes

- Generator
  - Fixed an issue where nested enums/unions would sometimes not use references.
  - Fixed an issue with TypeScript arrays and unions. Will now wrap in parens.

## 0.9.2

#### 🐞 Fixes

- Fixed TypeScript enum/union rendering discrepancies.

## 0.9.1

#### 🐞 Fixes

- Allow the schema name to be customized after creation.
- Fixed `HashMap` and `HashSet` schematic implementations.

## 0.9.0

#### 💥 Breaking

- Removed `T::META.fields` (use `generate_schema()` instead).
- Moved the TypeScript renderer to `schematic::renderers::typescript::TypeScriptRenderer`.
  - Removed `schematic::typescript::TypeScriptGenerator`.

#### 🚀 Updates

- Added a new schema layer that defines the structure of built-in Rust types and schematic
  configuration types.
  - Implements the new `Schematic` trait.
  - Types provided by the new `schematic_types` crate.
  - Hidden behind the `schema` feature flag (very experimental).
- Added `schematic::schema::SchemaGenerator` for generating outputs from schemas.
  - Uses renderers for generating the appropriate output.
  - Moves TypeScript to a renderer.
- Added JSON schema generation.
  - Behind a new `json_schema` feature.

## 0.8.1

#### 🚀 Updates

- Added `TypeScriptGenerator::add_custom` for mapping custom types.

## 0.8.0

#### 💥 Breaking

- Renamed `ConfigMeta` trait to `Meta`.

#### 🚀 Updates

- Added `ConfigEnum` trait that the `ConfigEnum` derive macro implements.
  - Trait contains `META`.
  - Trait provides a `variants()` method.
- Added `fields` to `Meta` trait.
  - Updated `Config` trait to implement fields.
- Added TypeScript type generation (experimental, will probably change).
  - Behind a new `typescript` feature.
  - Code can be generated with the `schematic::typescript::TypeScriptGenerator`.
- Updated partials to inherit `#[allow]`, `#[warn]`, and `#[deprecated]` attributes.

#### ⚙️ Internal

- Refactored `derive_enum` maro (should be backwards compatible).
