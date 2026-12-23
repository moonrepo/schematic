use super::create_span;
use super::json::prepare_content;
use crate::config::error::ConfigError;
use crate::config::parser::ParserError;
use crate::config::source::*;
use miette::NamedSource;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

/// Every keyword of JSON-LD 1.1 other than `@id` and `@type`, which are read
/// like any other key.
const UNSUPPORTED_KEYWORDS: &[&str] = &[
    "@base",
    "@container",
    "@context",
    "@direction",
    "@graph",
    "@import",
    "@included",
    "@index",
    "@json",
    "@language",
    "@list",
    "@nest",
    "@none",
    "@prefix",
    "@propagate",
    "@protected",
    "@reverse",
    "@set",
    "@value",
    "@version",
    "@vocab",
];

/// How many terms may be in the middle of being defined, each needed by the one
/// before it, as every one takes up some of the stack. It's the same number as
/// the limit that `serde_json` has on nested JSON, which doesn't apply to these,
/// as the terms are written as a flat list.
const MAX_TERM_DEPTH: usize = 128;

/// Parses `.jsonld` files, using their `@context` to work out which setting
/// each key refers to. Values are read as plain JSON.
///
/// It needs a vocabulary IRI, so [`ConfigLoader::new`](crate::ConfigLoader::new)
/// doesn't register it. Add it with
/// [`ConfigLoader::add_format`](crate::ConfigLoader::add_format).
///
/// ```
/// use schematic::{Config, ConfigLoader, JsonLdFormat};
///
/// #[derive(Config)]
/// struct AppConfig {
///     host: String,
///     port: u16,
/// }
///
/// let result = ConfigLoader::<AppConfig>::new()
///     .add_format(JsonLdFormat::new("https://example.com/config#"))
///     .code(
///         r#"{
///             "@context": { "listen": "port" },
///             "host": "localhost",
///             "listen": 8080
///         }"#,
///         "config.jsonld",
///     )?
///     .load()?;
///
/// assert_eq!(result.config.host, "localhost");
/// assert_eq!(result.config.port, 8080);
/// # Ok::<(), schematic::ConfigError>(())
/// ```
///
/// The IRI of a setting is the vocabulary IRI followed by its serde name, at
/// every level of nesting, so `port` above is `https://example.com/config#port`,
/// as it would be in a nested config. A key of another vocabulary keeps its full
/// IRI, like `https://schema.org/name`, so it's an unknown field by default, and
/// never mistaken for a setting.
///
/// This is a basic subset of JSON-LD, not a conforming processor. It supports:
///
/// - A `@context` in any object, either inline or the URL of a document
///   registered with [`with_context`](Self::with_context).
/// - Terms, prefixes, and `@vocab` within a context. A term set to null drops
///   its key.
/// - The keys `@id` and `@type`, and terms that alias them. They're kept as
///   those names, for a setting that's renamed to one, and their values aren't
///   resolved.
///
/// Any other keyword or feature is an error, like `@graph`, `@base`, or a term
/// with a `@context` of its own. A `@version` of `1.1`, the `@type` of a term,
/// and a `@container` of `@set` or `@list` are accepted but have no effect,
/// other than a `@type` of `@json`, described below.
///
/// Only keys are resolved. The context never changes a value, so `"a"` isn't
/// the same as `["a"]`, and nulls and nested lists are kept.
///
/// The keys of a map are resolved like any other, so one that matches a term is
/// renamed. To prevent that, define a term for the map's own key with either:
///
/// - `"@type": "@json"`, which keeps the whole value verbatim.
/// - `"@container": "@index"`, which only keeps the keys of the map itself. Its
///   values are still resolved.
///
/// A flattened map can't be protected, as its keys are written among those of
/// the config, so there's no key to define a term for.
pub struct JsonLdFormat {
    vocab: String,
    /// Documents by the URL that a `@context` refers to them with.
    contexts: HashMap<String, Value>,
}

impl JsonLdFormat {
    /// Create a format with the vocabulary of the config's settings. `vocab`
    /// is an absolute IRI that setting names are appended to as is, so it
    /// normally ends in `#` or `/`.
    pub fn new(vocab: impl Into<String>) -> Self {
        Self {
            vocab: vocab.into(),
            contexts: HashMap::new(),
        }
    }

    /// Register the document that a `@context` refers to with the URL, as
    /// contexts are never fetched. The URL is matched by its exact text, and
    /// the document must be an object with an `@context`, which is applied as
    /// if it were inline. Anything beside it in the document is ignored. An
    /// invalid document is an error once it's used.
    pub fn with_context(mut self, url: impl Into<String>, document: Value) -> Self {
        self.contexts.insert(url.into(), document);
        self
    }

    /// Rename the keys of every object within the value to the settings they
    /// refer to.
    fn resolve_value(
        &self,
        value: Value,
        context: &ActiveContext,
        path: &str,
    ) -> Result<Value, ResolveError> {
        match value {
            Value::Array(items) => items
                .into_iter()
                .enumerate()
                .map(|(index, item)| self.resolve_value(item, context, &join_index(path, index)))
                .collect(),
            Value::Object(object) => self.resolve_object(object, context, path),
            scalar => Ok(scalar),
        }
    }

    fn resolve_object(
        &self,
        mut object: Map<String, Value>,
        context: &ActiveContext,
        path: &str,
    ) -> Result<Value, ResolveError> {
        // Applied before any key is resolved, as keys written before it are
        // also in its scope. Not `remove`, which would reorder the keys.
        let scoped = match object.shift_remove("@context") {
            Some(local) => {
                let mut scoped = context.create_nested();
                scoped.apply(
                    &local,
                    &join_key(path, "@context"),
                    &self.contexts,
                    &mut vec![],
                )?;
                Some(scoped)
            }
            None => None,
        };
        let context = scoped.as_ref().unwrap_or(context);

        let mut resolved = Map::new();
        // The key that each name in `resolved` was written as, in the same order
        let mut written_keys: Vec<String> = vec![];

        for (key, value) in object {
            let path = join_key(path, &key);

            let name = match context.resolve_key(&key) {
                Ok(target) => self.get_name(target),
                Err(message) => return Err(ResolveError { path, message }),
            };

            let Some(name) = name else {
                continue;
            };

            // Only looked for once there is one, as it goes through every name
            if resolved.contains_key(&name)
                && let Some(index) = resolved.keys().position(|other| *other == name)
            {
                let other = &written_keys[index];

                return Err(ResolveError {
                    path,
                    message: format!("`{other}` and `{key}` both refer to `{name}`"),
                });
            }

            let term = context.get_term(&key);

            let value = match value {
                value if term.is_some_and(|term| term.is_json) => value,
                // The keys of an index are data, so only its values are resolved
                Value::Object(entries) if term.is_some_and(|term| term.is_index) => entries
                    .into_iter()
                    .map(|(key, value)| {
                        let value = self.resolve_value(value, context, &join_key(&path, &key))?;

                        Ok((key, value))
                    })
                    .collect::<Result<_, _>>()?,
                value => self.resolve_value(value, context, &path)?,
            };

            written_keys.push(key);
            resolved.insert(name, value);
        }

        Ok(Value::Object(resolved))
    }

    /// Return the name that a key is deserialized as, if it isn't dropped.
    /// The IRI of another vocabulary is kept whole, so that its keys are never
    /// mistaken for a setting.
    fn get_name(&self, target: Target) -> Option<String> {
        match target {
            Target::Iri(iri) => Some(match iri.strip_prefix(&self.vocab) {
                Some(name) if !name.is_empty() => name.to_owned(),
                _ => iri,
            }),
            Target::Keyword(name) | Target::Unmapped(name) => Some(name),
            Target::Ignored => None,
        }
    }
}

impl<T: DeserializeOwned> SourceFormat<T> for JsonLdFormat {
    fn should_parse(&self, source: &Source) -> bool {
        source.get_file_ext() == Some("jsonld")
    }

    fn parse(
        &self,
        source: &Source,
        content: &str,
        _cache_path: Option<&Path>,
    ) -> Result<T, ConfigError> {
        let content = prepare_content(source, content)?;

        let create_error = |path: String, span, message: String| ParserError {
            content: NamedSource::new(source.get_file_name(), content.to_owned()),
            path,
            span,
            message,
        };

        // The whole document is parsed before anything is deserialized, so a
        // syntax error is at the root, as serde_path_to_error writes it
        let document: Value = serde_json::from_str(&content).map_err(|error| {
            create_error(
                ".".into(),
                Some(create_span(&content, error.line(), error.column())),
                error.to_string(),
            )
        })?;

        let context = ActiveContext {
            vocab: Some(Cow::Borrowed(&self.vocab)),
            ..Default::default()
        };

        // A value holds no location, so neither error below has a span
        let document = self
            .resolve_value(document, &context, "")
            .map_err(|error| create_error(error.path, None, error.message))?;

        let result: T = serde_path_to_error::deserialize(document).map_err(|error| {
            create_error(
                error.path().to_string(),
                None,
                get_value_error_message(error.inner()),
            )
        })?;

        Ok(result)
    }
}

/// An error at a key, with its path as the document wrote it.
struct ResolveError {
    path: String,
    message: String,
}

/// What a key or the `@id` of a term refers to.
#[derive(Clone, PartialEq)]
enum Target {
    Iri(String),
    /// Either `@id` or `@type`.
    Keyword(String),
    /// A key that JSON-LD has no meaning for, so it's kept as written.
    Unmapped(String),
    /// A term set to null, whose key is dropped.
    Ignored,
}

struct Term {
    target: Target,
    is_index: bool,
    is_json: bool,
    is_prefix: bool,
}

/// The vocabulary and terms that apply to an object, from its own `@context`
/// and those of the objects that hold it. Those are borrowed, as a document may
/// have many nested contexts, and each would otherwise copy every term.
#[derive(Default)]
struct ActiveContext<'parent> {
    /// The context of the object that holds this one, unless it was reset.
    parent: Option<&'parent ActiveContext<'parent>>,
    vocab: Option<Cow<'parent, str>>,
    /// Terms that aren't the parent's. One is `None` while it's being defined,
    /// which hides the parent's.
    terms: HashMap<String, Option<Term>>,
}

impl ActiveContext<'_> {
    /// Create the context of an object within this one's.
    fn create_nested(&self) -> ActiveContext<'_> {
        ActiveContext {
            parent: Some(self),
            vocab: self.vocab.as_deref().map(Cow::Borrowed),
            terms: HashMap::new(),
        }
    }

    fn get_term(&self, key: &str) -> Option<&Term> {
        match self.terms.get(key) {
            Some(term) => term.as_ref(),
            None => self.parent?.get_term(key),
        }
    }

    fn resolve_key(&self, key: &str) -> Result<Target, String> {
        if key == "@id" || key == "@type" {
            return Ok(Target::Keyword(key.to_owned()));
        }

        if UNSUPPORTED_KEYWORDS.contains(&key) {
            return Err(format!("the JSON-LD keyword `{key}` is not supported"));
        }

        if let Some(term) = self.get_term(key) {
            return Ok(term.target.clone());
        }

        if key.is_empty() || is_keyword_like(key) {
            return Ok(Target::Unmapped(key.to_owned()));
        }

        if has_inner_colon(key) {
            if let Some((prefix, suffix)) = split_prefix(key)
                && let Some(Term {
                    target: Target::Iri(iri),
                    is_prefix: true,
                    ..
                }) = self.get_term(prefix)
            {
                return Ok(Target::Iri(format!("{iri}{suffix}")));
            }

            return Ok(Target::Iri(key.to_owned()));
        }

        match &self.vocab {
            Some(vocab) => Ok(Target::Iri(format!("{vocab}{key}"))),
            None => Err(format!(
                "`{key}` is not defined by the context, which has no `@vocab`"
            )),
        }
    }

    /// Apply the value of a `@context`, which is at the path. `applying` holds
    /// the URLs of the registered documents that the value is within, each
    /// referred to by the one before it.
    fn apply<'a>(
        &mut self,
        local: &'a Value,
        path: &str,
        documents: &'a HashMap<String, Value>,
        applying: &mut Vec<&'a str>,
    ) -> Result<(), ResolveError> {
        match local {
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    self.apply(item, &join_index(path, index), documents, applying)?;
                }

                Ok(())
            }
            Value::Null => {
                *self = Self::default();

                Ok(())
            }
            Value::Object(object) => self.apply_object(object, path),
            Value::String(url) => self.apply_registered(url, path, documents, applying),
            _ => Err(ResolveError {
                path: path.to_owned(),
                message: "a context must be an object, an array, a URL, or null".into(),
            }),
        }
    }

    /// Apply the `@context` of the document registered with the URL, which is
    /// at the path.
    fn apply_registered<'a>(
        &mut self,
        url: &'a str,
        path: &str,
        documents: &'a HashMap<String, Value>,
        applying: &mut Vec<&'a str>,
    ) -> Result<(), ResolveError> {
        let fail = |message: String| {
            Err(ResolveError {
                path: path.to_owned(),
                message,
            })
        };

        if applying.contains(&url) {
            return fail(format!("the context `{url}` refers to itself"));
        }

        let Some(document) = documents.get(url) else {
            return fail(format!(
                "the context `{url}` must be registered with `JsonLdFormat::with_context`, as it's never fetched"
            ));
        };

        let Some(local) = document.get("@context") else {
            return fail(format!(
                "the document registered for the context `{url}` must be an object with an `@context`"
            ));
        };

        let in_loaded_file = applying.is_empty();

        applying.push(url);

        self.apply(local, "@context", documents, applying)
            .map_err(|error| {
                // Only the first URL is in the file that the error shows. The
                // rest are still in `applying`, which ends where it failed.
                if in_loaded_file {
                    ResolveError {
                        path: path.to_owned(),
                        message: format!(
                            "in the context `{}`, at `{}`: {}",
                            applying.join("` -> `"),
                            error.path,
                            error.message
                        ),
                    }
                } else {
                    error
                }
            })?;

        applying.pop();

        Ok(())
    }

    fn apply_object(
        &mut self,
        object: &Map<String, Value>,
        path: &str,
    ) -> Result<(), ResolveError> {
        if let Some(version) = object.get("@version")
            && version.as_f64() != Some(1.1)
        {
            return Err(ResolveError {
                path: join_key(path, "@version"),
                message: "`@version` must be the number `1.1`".into(),
            });
        }

        // Before the terms, as they're resolved with it
        if let Some(vocab) = object.get("@vocab") {
            self.vocab = self
                .resolve_vocab(vocab, object)
                .map_err(|message| ResolveError {
                    path: join_key(path, "@vocab"),
                    message,
                })?
                .map(Cow::Owned);
        }

        let mut definer = TermDefiner {
            context: self,
            path,
            pending: object
                .iter()
                .filter(|(key, _)| *key != "@version" && *key != "@vocab")
                .map(|(key, value)| (key.as_str(), value))
                .collect(),
            defining: vec![],
        };

        for key in object.keys() {
            definer.define(key)?;
        }

        Ok(())
    }

    /// Resolve the `@vocab` of the context object.
    fn resolve_vocab(
        &self,
        value: &Value,
        object: &Map<String, Value>,
    ) -> Result<Option<String>, String> {
        match value {
            Value::Null => return Ok(None),
            Value::String(vocab) if has_inner_colon(vocab) => {
                // It would otherwise be read as an absolute IRI, or with what
                // an earlier context defined, and neither is what was meant
                if let Some((prefix, _)) = split_prefix(vocab)
                    && object.contains_key(prefix)
                {
                    return Err(format!(
                        "the prefix `{prefix}` must be defined by an earlier context, as `@vocab` is resolved before the terms of its own"
                    ));
                }

                if let Target::Iri(iri) = self.resolve_key(vocab)? {
                    return Ok(Some(iri));
                }
            }
            _ => {}
        };

        Err("`@vocab` must be null, or an absolute or prefixed IRI".into())
    }
}

/// Defines the terms of a context object. A term may refer to another that's
/// written after it, so each is defined when it's first needed.
struct TermDefiner<'context, 'parent, 'object> {
    context: &'context mut ActiveContext<'parent>,
    /// Path to the context object.
    path: &'context str,
    /// Terms that haven't been defined yet.
    pending: HashMap<&'object str, &'object Value>,
    /// Terms being defined, each needed by the one before it.
    defining: Vec<&'object str>,
}

impl<'object> TermDefiner<'_, '_, 'object> {
    /// Define the term, unless it already is, or the object doesn't have it.
    fn define(&mut self, term: &'object str) -> Result<(), ResolveError> {
        let path = join_key(self.path, term);

        if let Some(index) = self.defining.iter().position(|other| *other == term) {
            let mut cycle = self.defining[index..].to_vec();
            cycle.push(term);

            return Err(ResolveError {
                path,
                message: format!(
                    "the term `{term}` refers to itself, through `{}`",
                    cycle.join("` -> `")
                ),
            });
        }

        let Some(definition) = self.pending.remove(term) else {
            return Ok(());
        };

        if self.defining.len() == MAX_TERM_DEPTH {
            return Err(ResolveError {
                path,
                message: format!(
                    "the term `{term}` is in a chain of more than {MAX_TERM_DEPTH} terms, each referring to the next"
                ),
            });
        }

        // An earlier context may have defined it, which would otherwise be
        // found when the term is resolved as if undefined
        self.context.terms.insert(term.to_owned(), None);
        self.defining.push(term);

        let definition = self.create_term(term, definition, path)?;

        self.defining.pop();
        self.context.terms.insert(term.to_owned(), Some(definition));

        Ok(())
    }

    fn create_term(
        &mut self,
        term: &'object str,
        definition: &'object Value,
        path: String,
    ) -> Result<Term, ResolveError> {
        if term.is_empty() {
            return Err(ResolveError {
                path,
                message: "a term can't be empty".into(),
            });
        }

        if term.starts_with('@') {
            return Err(ResolveError {
                path,
                message: format!("`{term}` is not supported in a context"),
            });
        }

        let mut id = Some(term);
        let mut id_path = path.clone();
        let mut prefix_path = path.clone();
        let mut is_index = false;
        let mut is_json = false;
        let mut is_prefix = false;

        match definition {
            Value::Null => {
                id = None;
            }
            Value::String(iri) => {
                id = Some(iri);
            }
            Value::Object(entries) => {
                for (key, value) in entries {
                    let path = join_key(&path, key);

                    let result = match key.as_str() {
                        "@id" => {
                            id_path = path.clone();

                            parse_id(value).map(|value| id = value)
                        }
                        "@type" => parse_type(value).map(|value| is_json = value == "@json"),
                        "@container" => {
                            parse_container(value).map(|value| is_index = value == "@index")
                        }
                        "@prefix" => {
                            prefix_path = path.clone();

                            parse_prefix(term, value).map(|value| is_prefix = value)
                        }
                        _ => Err(format!("`{key}` is not supported in a term")),
                    };

                    result.map_err(|message| ResolveError { path, message })?;
                }
            }
            _ => {
                return Err(ResolveError {
                    path,
                    message: "a term must be a string, an object, or null".into(),
                });
            }
        };

        let target = match id {
            Some(id) => self.resolve_id(term, id, id_path)?,
            None => Target::Ignored,
        };

        if let Some(id) = id
            && id != term
            && (term.contains('/') || has_inner_colon(term.strip_suffix(':').unwrap_or(term)))
        {
            self.define_references(term, term)?;

            if self.context.resolve_key(term).as_ref() != Ok(&target) {
                return Err(ResolveError {
                    path,
                    message: format!(
                        "a term with a `:` or `/` must keep its own IRI, so `{term}` can't be redefined as `{id}`"
                    ),
                });
            }
        }

        if is_prefix && matches!(target, Target::Keyword(_)) {
            return Err(ResolveError {
                path: prefix_path,
                message: format!("the term `{term}` can't be a prefix, as it's a keyword alias"),
            });
        }

        // Only the string form is a prefix without asking to be, and only when it
        // names another IRI, that ends in a delimiter that a suffix can follow
        if definition.is_string()
            && id != Some(term)
            && !term.contains([':', '/'])
            && let Target::Iri(iri) = &target
        {
            is_prefix = iri.starts_with("_:") || iri.ends_with([':', '/', '?', '#', '[', ']', '@']);
        }

        Ok(Term {
            target,
            is_index,
            is_json,
            is_prefix,
        })
    }

    /// Resolve the `@id` of a term, which is the term itself when it has none.
    fn resolve_id(
        &mut self,
        term: &str,
        id: &'object str,
        path: String,
    ) -> Result<Target, ResolveError> {
        self.define_references(term, id)?;

        // Unlike a key, a term without an `@id` of its own applies any prefix
        // that has an IRI, even one that isn't allowed to be a prefix
        if id == term
            && let Some((prefix, suffix)) = split_prefix(term)
            && let Some(Term {
                target: Target::Iri(iri),
                ..
            }) = self.context.get_term(prefix)
        {
            return Ok(Target::Iri(format!("{iri}{suffix}")));
        }

        let message = match self.context.resolve_key(id) {
            Ok(target @ (Target::Iri(_) | Target::Keyword(_))) => return Ok(target),
            Ok(_) => format!("`{id}` must be an IRI, `@id`, or `@type`"),
            Err(message) => message,
        };

        Err(ResolveError { path, message })
    }

    /// Define what the `@id` of a term is resolved with, either the term it
    /// names or the one that prefixes it.
    fn define_references(&mut self, term: &str, id: &'object str) -> Result<(), ResolveError> {
        // Naming itself is how a term asks to be resolved as if undefined
        if id != term {
            self.define(id)?;
        }

        if self.context.get_term(id).is_none()
            && let Some((prefix, _)) = split_prefix(id)
        {
            self.define(prefix)?;
        }

        Ok(())
    }
}

fn parse_id(value: &Value) -> Result<Option<&str>, String> {
    match value {
        Value::Null => Ok(None),
        Value::String(id) => Ok(Some(id)),
        _ => Err("`@id` must be a string or null".into()),
    }
}

fn parse_type(value: &Value) -> Result<&str, String> {
    value
        .as_str()
        .ok_or_else(|| "`@type` must be a string".into())
}

fn parse_container(value: &Value) -> Result<&str, String> {
    let container = match value {
        Value::Array(items) if items.len() == 1 => &items[0],
        value => value,
    };

    match container.as_str() {
        Some(container @ ("@index" | "@list" | "@set")) => Ok(container),
        _ => Err("`@container` must be one of `@index`, `@list`, or `@set`".into()),
    }
}

fn parse_prefix(term: &str, value: &Value) -> Result<bool, String> {
    if term.contains([':', '/']) {
        return Err(format!(
            "`@prefix` is not supported on `{term}`, as a prefix can't contain a `:` or `/`"
        ));
    }

    value
        .as_bool()
        .ok_or_else(|| "`@prefix` must be a boolean".into())
}

/// Whether the key is `@` followed only by letters, which JSON-LD reserves for
/// keywords that it may add.
fn is_keyword_like(key: &str) -> bool {
    key.strip_prefix('@')
        .is_some_and(|name| !name.is_empty() && name.chars().all(|char| char.is_ascii_alphabetic()))
}

/// Whether the key has a colon after its first character, so it's an IRI,
/// either absolute or prefixed.
fn has_inner_colon(key: &str) -> bool {
    key.chars().skip(1).any(|char| char == ':')
}

/// Split a key into what may be a prefix and its suffix, unless it's a blank
/// node or an absolute IRI, whose scheme is never a prefix.
fn split_prefix(key: &str) -> Option<(&str, &str)> {
    key.split_once(':')
        .filter(|(prefix, suffix)| *prefix != "_" && !suffix.starts_with("//"))
}

/// Return the message of an error from deserializing a value. A value has no
/// positions, so any that the error has is within a string that was parsed on its
/// own, like a map key that's a number, or a setting that parses its string as
/// JSON. It's not a position in the file, so it's removed.
fn get_value_error_message(error: &serde_json::Error) -> String {
    let message = error.to_string();

    if error.line() > 0
        && let Some(message) = message.strip_suffix(&format!(
            " at line {} column {}",
            error.line(),
            error.column()
        ))
    {
        return message.to_owned();
    }

    message
}

fn join_key(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

/// As serde_path_to_error writes it.
fn join_index(path: &str, index: usize) -> String {
    format!("{path}[{index}]")
}
