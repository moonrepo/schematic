#![allow(dead_code)]

use schematic::*;
use serde_json::{Value, json};
use starbase_sandbox::create_empty_sandbox;
use std::collections::BTreeMap;
use std::fmt::Debug;

const VOCAB: &str = "https://example.com/config#";

#[derive(Debug, Config, PartialEq)]
struct ServerConfig {
    port: u16,
    host: String,
    env: BTreeMap<String, String>,
}

#[derive(Debug, Config, PartialEq)]
struct AppConfig {
    name: String,
    port: u16,
    tags: Vec<String>,
    matrix: Vec<Vec<u8>>,
    env: BTreeMap<String, String>,
    options: BTreeMap<String, Option<String>>,
    data: BTreeMap<String, Value>,
    #[setting(nested)]
    server: ServerConfig,
    #[setting(nested)]
    servers: Vec<ServerConfig>,
    #[setting(nested)]
    by_name: BTreeMap<String, ServerConfig>,
}

// Accepts any key, to see what each was resolved to
#[derive(Debug, Config)]
struct KeysConfig {
    #[setting(nested)]
    nested: NestedKeysConfig,
    #[setting(flatten)]
    rest: BTreeMap<String, Value>,
}

#[derive(Debug, Config)]
struct NestedKeysConfig {
    #[setting(flatten)]
    rest: BTreeMap<String, Value>,
}

fn load_file<T: Config>(code: &str, file: &str) -> Result<T, ConfigError> {
    load_file_with(JsonLdFormat::new(VOCAB), code, file)
}

fn load_file_with<T: Config>(
    format: JsonLdFormat,
    code: &str,
    file: &str,
) -> Result<T, ConfigError> {
    ConfigLoader::<T>::new()
        .add_format(format)
        .code(code, file)?
        .load()
        .map(|result| result.config)
}

fn load<T: Config>(document: Value) -> T {
    load_file(&document.to_string(), "code.jsonld").unwrap()
}

/// Return the path and message of the parse error, which has no span as it's
/// from after the document was parsed.
fn load_error<T: Config + Debug>(document: Value) -> (String, String) {
    load_error_with::<T>(JsonLdFormat::new(VOCAB), document)
}

fn load_error_with<T: Config + Debug>(format: JsonLdFormat, document: Value) -> (String, String) {
    let error = load_file_with::<T>(format, &document.to_string(), "code.jsonld").unwrap_err();

    let ConfigError::Parser { error, .. } = error else {
        panic!("expected a parser error, got {error:?}");
    };

    assert_eq!(error.span, None);

    (error.path, error.message)
}

fn assert_error<T: Config + Debug>(document: Value, path: &str, message: &str) {
    let (actual_path, actual_message) = load_error::<T>(document);

    assert_eq!(
        (actual_path.as_str(), actual_message.as_str()),
        (path, message)
    );
}

/// Assert the error of a `@context`, with a path relative to it.
fn assert_context_error(context: Value, path: &str, message: &str) {
    assert_error::<AppConfig>(
        json!({ "@context": context }),
        &format!("@context{path}"),
        message,
    );
}

/// Assert that the document loads as it does from a `.json` file.
fn assert_same_as_json(document: Value) -> AppConfig {
    let code = document.to_string();
    let config = load_file::<AppConfig>(&code, "code.jsonld").unwrap();

    assert_eq!(
        config,
        load_file::<AppConfig>(&code, "code.json").unwrap(),
        "{code}"
    );

    config
}

/// Assert what the key is resolved to, at the root and within a nested config,
/// or that it's dropped.
fn assert_key(context: Value, key: &str, expected: Option<&str>) {
    let expected = expected
        .map(|name| BTreeMap::from([(name.to_owned(), json!(1))]))
        .unwrap_or_default();

    let config = load::<KeysConfig>(json!({
        "@context": context,
        key: 1,
        "https://example.com/config#nested": { key: 1 },
    }));

    assert_eq!(config.rest, expected, "`{key}` at the root");
    assert_eq!(config.nested.rest, expected, "`{key}` within a config");
}

/// Assert that the key fails, at the root and within a nested config.
fn assert_key_error(context: Value, key: &str, message: &str) {
    assert_error::<KeysConfig>(json!({ "@context": context, key: 1 }), key, message);
    assert_error::<KeysConfig>(
        json!({
            "@context": context,
            "https://example.com/config#nested": { key: 1 },
        }),
        &format!("https://example.com/config#nested.{key}"),
        message,
    );
}

mod documents {
    use super::*;

    #[test]
    fn loads_without_a_context() {
        let config = assert_same_as_json(json!({
            "name": "app",
            "port": 80,
            "env": { "a:b": "1", "@scope/pkg": "2", "https://x.com/y": "3", "": "4", ":z": "5", "_:q": "6", "@": "7", "@abc": "8" },
            "server": { "host": "localhost" },
            "servers": [{ "port": 1 }, { "port": 2 }],
            "by_name": { "a": { "port": 3 } },
        }));

        assert_eq!(config.name, "app");
        assert_eq!(config.port, 80);
        assert_eq!(config.env.len(), 8);
        assert_eq!(config.servers[1].port, 2);
        assert_eq!(config.by_name["a"].port, 3);
    }

    #[test]
    fn supports_comments_and_trailing_commas() {
        let config = load_file::<AppConfig>(
            "{\n  // Comment\n  \"port\": 80, /* Another */\n}",
            "code.jsonld",
        )
        .unwrap();

        assert_eq!(config.port, 80);
    }

    #[test]
    fn supports_blank_content() {
        for code in ["", "  \n", "// comment\n", "/* comment */"] {
            let config = load_file::<AppConfig>(code, "code.jsonld").unwrap();

            assert_eq!(config.name, "");
        }
    }

    #[test]
    fn only_parses_its_extension() {
        let code = r#"{ "@context": {}, "port": 80 }"#;

        assert_eq!(
            load_file::<AppConfig>(code, "code.jsonld").unwrap().port,
            80
        );
        assert!(matches!(
            load_file::<AppConfig>(code, "code.json").unwrap_err(),
            ConfigError::Parser { .. }
        ));

        // Without the JSON format, which is asked first
        let error = ConfigLoader::<AppConfig>::default()
            .add_format(JsonLdFormat::new(VOCAB))
            .code(code, "code.json")
            .unwrap()
            .load()
            .err()
            .unwrap();

        assert!(matches!(error, ConfigError::NoMatchingFormat { .. }));
    }

    #[test]
    fn requires_registering() {
        let error = ConfigLoader::<AppConfig>::new()
            .code("{}", "code.jsonld")
            .unwrap()
            .load()
            .err()
            .unwrap();

        assert!(matches!(error, ConfigError::NoMatchingFormat { .. }));
    }

    // Expanding and compacting the document would change each of these
    #[test]
    fn keeps_values_as_written() {
        let config = assert_same_as_json(json!({ "tags": ["a"] }));

        assert_eq!(config.tags, ["a"]);

        let config = assert_same_as_json(json!({ "matrix": [[1, 2], [], [3]] }));

        assert_eq!(config.matrix, [vec![1, 2], vec![], vec![3]]);

        let config = assert_same_as_json(json!({ "options": { "a": null, "b": "c" } }));

        assert_eq!(
            config.options,
            BTreeMap::from([("a".into(), None), ("b".into(), Some("c".into()))])
        );

        let config = assert_same_as_json(json!({ "tags": [], "env": {}, "data": { "a": [{}] } }));

        assert!(config.tags.is_empty());
        assert!(config.env.is_empty());
        assert_eq!(config.data["a"], json!([{}]));
    }

    #[test]
    fn uses_the_last_of_a_repeated_key() {
        let config = load_file::<AppConfig>(r#"{ "port": 1, "port": 2 }"#, "code.jsonld").unwrap();

        assert_eq!(config.port, 2);
    }

    #[test]
    fn extends_a_json_file() {
        #[derive(Debug, Config)]
        struct ExtendingConfig {
            #[setting(extend)]
            extends: Option<String>,
            name: String,
            port: u16,
        }

        let sandbox = create_empty_sandbox();
        sandbox.create_file("base.json", r#"{ "name": "base", "port": 1 }"#);
        sandbox.create_file(
            "config.jsonld",
            r#"{ "@context": { "parent": "extends", "listen": "port" }, "parent": "./base.json", "listen": 2 }"#,
        );

        let result = ConfigLoader::<ExtendingConfig>::new()
            .add_format(JsonLdFormat::new(VOCAB))
            .file(sandbox.path().join("config.jsonld"))
            .unwrap()
            .load()
            .unwrap();

        assert_eq!(result.config.name, "base");
        assert_eq!(result.config.port, 2);

        let files = result
            .layers
            .iter()
            .filter_map(|layer| match &layer.source {
                Source::File { path, .. } => path.file_name()?.to_str(),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(files, ["base.json", "config.jsonld"]);
    }
}

mod keys {
    use super::*;

    #[test]
    fn keeps_id_and_type() {
        assert_key(json!({}), "@id", Some("@id"));
        assert_key(json!({}), "@type", Some("@type"));
        assert_key(json!(null), "@id", Some("@id"));
    }

    #[test]
    fn errors_for_every_other_keyword() {
        // `@context` is the only one with a meaning
        for keyword in [
            "@base",
            "@container",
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
        ] {
            assert_key_error(
                json!({}),
                keyword,
                &format!("the JSON-LD keyword `{keyword}` is not supported"),
            );
        }
    }

    #[test]
    fn drops_a_null_term() {
        assert_key(json!({ "note": null }), "note", None);
        assert_key(json!({ "note": { "@id": null } }), "note", None);
        assert_key(json!({ "cfg:note": null }), "cfg:note", None);
    }

    // It may hold anything, as it's never read
    #[test]
    fn ignores_the_value_of_a_null_term() {
        let config = load::<AppConfig>(json!({
            "@context": { "note": null },
            "note": { "@graph": [] },
            "port": 80,
        }));

        assert_eq!(config.port, 80);
    }

    #[test]
    fn resolves_a_term() {
        assert_key(json!({ "listen": "port" }), "listen", Some("port"));
        assert_key(
            json!({ "listen": "https://example.com/config#port" }),
            "listen",
            Some("port"),
        );
        assert_key(
            json!({ "listen": { "@id": "https://example.com/config#port" } }),
            "listen",
            Some("port"),
        );
        assert_key(
            json!({ "listen": "https://schema.org/port" }),
            "listen",
            Some("https://schema.org/port"),
        );
        assert_key(json!({ "kind": "@type" }), "kind", Some("@type"));
        assert_key(json!({ "key": { "@id": "@id" } }), "key", Some("@id"));
    }

    #[test]
    fn keeps_a_key_without_a_meaning() {
        for key in ["", "@foo", "@FooBar"] {
            assert_key(json!({}), key, Some(key));
            assert_key(json!(null), key, Some(key));
            assert_key(json!({ "@vocab": "https://schema.org/" }), key, Some(key));
        }
    }

    #[test]
    fn keeps_an_iri() {
        assert_key(json!({}), "_:port", Some("_:port"));
        assert_key(
            json!({}),
            "https://schema.org/port",
            Some("https://schema.org/port"),
        );
        // Not a prefixed key, even when the scheme is a prefix
        assert_key(
            json!({ "https": "https://example.com/config#" }),
            "https://port",
            Some("https://port"),
        );
    }

    #[test]
    fn resolves_a_prefix() {
        let context = json!({
            "cfg": "https://example.com/config#",
            "schema": { "@id": "https://schema.org/", "@prefix": true },
        });

        assert_key(context.clone(), "cfg:port", Some("port"));
        assert_key(context.clone(), "cfg:a:b", Some("a:b"));
        assert_key(context, "schema:port", Some("https://schema.org/port"));
        assert_key(json!({ "node": "_:n" }), "node:port", Some("_:nport"));
    }

    #[test]
    fn resolves_a_prefix_ending_in_a_delimiter() {
        for delimiter in [":", "/", "?", "#", "[", "]", "@"] {
            let iri = format!("https://schema.org/a{delimiter}");

            assert_key(
                json!({ "schema": iri }),
                "schema:port",
                Some(&format!("{iri}port")),
            );
        }
    }

    #[test]
    fn keeps_anything_else_with_a_colon() {
        assert_key(json!({}), "cfg:port", Some("cfg:port"));
        assert_key(json!({}), "cfg:", Some("cfg:"));

        for definition in [
            // Doesn't end in a delimiter
            json!("https://example.com/config"),
            // Has to ask to be a prefix
            json!({ "@id": "https://example.com/config#" }),
            json!({ "@id": "https://example.com/config#", "@prefix": false }),
            json!("@type"),
            json!(null),
        ] {
            assert_key(json!({ "cfg": definition }), "cfg:port", Some("cfg:port"));
        }

        // Its IRI ends in a delimiter, but it's named after itself
        assert_key(json!({ "cfg#": "cfg#" }), "cfg#:port", Some("cfg#:port"));
        assert_key(
            json!([{ "node": "_:n" }, { "@vocab": "node:", "cfg": "cfg" }]),
            "cfg:port",
            Some("cfg:port"),
        );
    }

    #[test]
    fn resolves_with_the_vocabulary() {
        assert_key(json!({}), "port", Some("port"));
        assert_key(json!({}), "@scope/pkg", Some("@scope/pkg"));
        assert_key(json!({}), ":port", Some(":port"));
        assert_key(json!({}), "@", Some("@"));
        assert_key(
            json!({ "@vocab": "https://schema.org/" }),
            "port",
            Some("https://schema.org/port"),
        );

        // Unlike `@` followed only by letters, which has no meaning
        for key in ["@scope/pkg", "@"] {
            assert_key(
                json!({ "@vocab": "https://schema.org/" }),
                key,
                Some(&format!("https://schema.org/{key}")),
            );
        }
    }

    #[test]
    fn errors_without_a_vocabulary() {
        for context in [json!(null), json!({ "@vocab": null })] {
            assert_key_error(
                context,
                "port",
                "`port` is not defined by the context, which has no `@vocab`",
            );
        }
    }

    #[test]
    fn reduces_the_full_iri_of_a_setting() {
        assert_key(json!({}), "https://example.com/config#port", Some("port"));
        // Nothing would be left of it
        assert_key(
            json!({}),
            "https://example.com/config#",
            Some("https://example.com/config#"),
        );
    }

    #[test]
    fn errors_when_two_keys_are_the_same_setting() {
        assert_error::<AppConfig>(
            json!({
                "@context": { "cfg": "https://example.com/config#" },
                "server": { "port": 1, "cfg:port": 2 },
            }),
            "server.cfg:port",
            "`port` and `cfg:port` both refer to `port`",
        );
        assert_error::<AppConfig>(
            json!({ "@context": { "kind": "@type" }, "kind": "a", "@type": "b" }),
            "@type",
            "`kind` and `@type` both refer to `@type`",
        );
        // Neither the keys between them nor a dropped one is named
        assert_error::<AppConfig>(
            json!({
                "@context": { "note": null, "listen": "port", "title": "name" },
                "note": 1,
                "title": "a",
                "listen": 1,
                "tags": [],
                "port": 2,
            }),
            "port",
            "`listen` and `port` both refer to `port`",
        );
    }
}

mod contexts {
    use super::*;

    #[test]
    fn applies_to_keys_before_it() {
        let config = load::<AppConfig>(json!({
            "listen": 80,
            "server": { "listen": 81 },
            "@context": { "listen": "port" },
        }));

        assert_eq!(config.port, 80);
        assert_eq!(config.server.port, 81);
    }

    #[test]
    fn applies_an_array_in_order() {
        let context = json!([
            { "cfg": "https://example.com/config#", "listen": "https://schema.org/port" },
            { "listen": "cfg:port" },
        ]);

        assert_key(context, "listen", Some("port"));

        // Without the earlier definition, it's the vocabulary's
        assert_key(
            json!([{ "port": "https://schema.org/port" }, { "port": "port" }]),
            "port",
            Some("port"),
        );
        assert_key(json!([]), "port", Some("port"));
    }

    #[test]
    fn null_resets_the_vocabulary_and_terms() {
        assert_key_error(
            json!([{ "listen": "port" }, null]),
            "listen",
            "`listen` is not defined by the context, which has no `@vocab`",
        );
        assert_key(
            json!([
                { "listen": "https://schema.org/port" },
                null,
                { "@vocab": "https://example.com/config#" },
            ]),
            "listen",
            Some("listen"),
        );
    }

    #[test]
    fn scopes_a_nested_context_to_its_object() {
        let config = load::<AppConfig>(json!({
            "@context": { "listen": "port", "address": "host" },
            "server": {
                "@context": { "listen": "https://example.com/config#host" },
                "listen": "localhost",
                "port": 1,
            },
            "servers": [
                { "@context": { "p": "port" }, "p": 2, "address": "a" },
                { "listen": 3 },
            ],
            "listen": 80,
        }));

        assert_eq!(config.port, 80);
        assert_eq!(config.server.host, "localhost");
        assert_eq!(config.server.port, 1);
        assert_eq!(config.servers[0].port, 2);
        assert_eq!(config.servers[0].host, "a");
        assert_eq!(config.servers[1].port, 3);

        // Which no longer applies to the next item
        assert_error::<AppConfig>(
            json!({ "servers": [{ "@context": { "p": "port" }, "p": 2 }, { "p": 3 }] }),
            "servers[1].p",
            "unknown field `p`, expected one of `port`, `host`, `env`",
        );
    }

    #[test]
    fn redefines_an_inherited_term_for_its_object() {
        let config = load::<KeysConfig>(json!({
            "@context": { "a": "https://schema.org/a", "nested": { "@container": "@index" } },
            "before": { "a": 1 },
            "target": { "@context": { "a": "b" }, "a": 1 },
            "null": { "@context": { "a": null }, "a": 1 },
            // Rather than what the outer context defined
            "itself": { "@context": { "a": "a" }, "a": 1 },
            "without_id": { "@context": { "a": {} }, "a": 1 },
            "within": { "@context": { "a": "b" }, "c": [{ "a": 1 }] },
            // No longer an index
            "flags": { "@context": { "nested": {} }, "nested": { "a": 1 } },
            "after": { "a": 1 },
            "a": 1,
        }));

        assert_eq!(
            json!(config.rest),
            json!({
                "before": { "https://schema.org/a": 1 },
                "target": { "b": 1 },
                "null": {},
                "itself": { "a": 1 },
                "without_id": { "a": 1 },
                "within": { "c": [{ "b": 1 }] },
                "flags": { "nested": { "https://schema.org/a": 1 } },
                "after": { "https://schema.org/a": 1 },
                "https://schema.org/a": 1,
            })
        );
    }

    #[test]
    fn defines_nested_terms_with_inherited_ones() {
        let config = load::<KeysConfig>(json!({
            "@context": {
                "s": "https://schema.org/",
                "a": "s:a",
                "s:x": null,
                "cfg": { "@id": "https://example.com/config#" },
                "x:y": {},
                "index": { "@container": "@index" },
                "json": { "@type": "@json" },
            },
            "prefix": { "@context": { "b": "s:b" }, "b": 1, "s:c": 1 },
            "term": { "@context": { "b": "a" }, "b": 1 },
            "vocab": { "@context": { "@vocab": "s:v/" }, "b": 1, "a": 1 },
            // An earlier definition keeps the prefix that it was defined with
            "redefined_prefix": { "@context": { "s": "https://s.org/", "b": "s:b" }, "a": 1, "b": 1 },
            "undropped": { "@context": { "s:x": {} }, "s:x": 1 },
            // Which a key can't use as a prefix
            "unusable_prefix": { "@context": { "cfg:port": {} }, "cfg:port": 1 },
            // Has the prefix that's being defined, but is already a term
            "colon": { "@context": { "x": "x:y" }, "x": 1 },
            "flags": {
                "@context": { "listen": "port" },
                "index": { "listen": { "listen": 1 } },
                "json": { "listen": { "@graph": [] } },
            },
            "s:x": 1,
        }));

        assert_eq!(
            json!(config.rest),
            json!({
                "prefix": { "https://schema.org/b": 1, "https://schema.org/c": 1 },
                "term": { "https://schema.org/a": 1 },
                "vocab": { "https://schema.org/v/b": 1, "https://schema.org/a": 1 },
                "redefined_prefix": { "https://schema.org/a": 1, "https://s.org/b": 1 },
                "undropped": { "https://schema.org/x": 1 },
                "unusable_prefix": { "port": 1 },
                "colon": { "x:y": 1 },
                "flags": {
                    "index": { "listen": { "port": 1 } },
                    "json": { "listen": { "@graph": [] } },
                },
            })
        );
    }

    #[test]
    fn resets_an_inherited_context_for_its_object() {
        let config = load::<KeysConfig>(json!({
            "@context": { "a": "https://schema.org/a", "s": "https://schema.org/" },
            "reset": {
                "@context": [
                    { "b": "s:b" },
                    null,
                    { "@vocab": "https://example.com/config#", "c": "https://schema.org/c" },
                ],
                "a": 1,
                "b": 1,
                "c": 1,
                "s:d": 1,
            },
            "after": { "a": 1, "b": 1, "c": 1, "s:d": 1 },
        }));

        assert_eq!(
            json!(config.rest),
            json!({
                "reset": { "a": 1, "b": 1, "https://schema.org/c": 1, "s:d": 1 },
                "after": { "https://schema.org/a": 1, "b": 1, "c": 1, "https://schema.org/d": 1 },
            })
        );

        assert_error::<KeysConfig>(
            json!({
                "@context": { "a": "b" },
                "reset": { "@context": [null, { "c": "https://schema.org/c" }], "c": 1, "a": 1 },
            }),
            "reset.a",
            "`a` is not defined by the context, which has no `@vocab`",
        );
    }

    #[test]
    fn inherits_through_every_level() {
        let config = load::<KeysConfig>(json!({
            "@context": { "a": "a1", "b": "b1", "c": "c1" },
            "x": {
                "@context": { "b": "b2", "c": "c2", "@vocab": "https://schema.org/" },
                "x": {
                    "@context": { "c": "c3", "d": "a" },
                    "b": 1, "c": 1, "d": 1, "e": 1,
                },
                "a": 1, "b": 1, "c": 1, "d": 1,
            },
            "a": 1, "b": 1, "c": 1, "d": 1,
        }));

        assert_eq!(
            json!(config.rest),
            json!({
                "x": {
                    "https://schema.org/x": {
                        "a1": 1,
                        "https://schema.org/b2": 1,
                        "https://schema.org/c3": 1,
                        "https://schema.org/e": 1,
                    },
                    "a1": 1,
                    "https://schema.org/b2": 1,
                    "https://schema.org/c2": 1,
                    "https://schema.org/d": 1,
                },
                "a1": 1, "b1": 1, "c1": 1, "d": 1,
            })
        );
    }

    #[test]
    fn defines_terms_out_of_order() {
        let context = json!({
            "a": "b",
            "b": "cfg:port",
            "cfg:host": { "@type": "@id" },
            "cfg": "https://example.com/config#",
        });

        assert_key(context.clone(), "a", Some("port"));
        assert_key(context.clone(), "b", Some("port"));
        assert_key(context, "cfg:host", Some("host"));

        // Rather than what an earlier context defined
        assert_key(
            json!([{ "b": "https://schema.org/port" }, { "a": "b", "b": "port" }]),
            "a",
            Some("port"),
        );
    }

    #[test]
    fn supports_a_term_equal_to_its_id() {
        assert_key(json!({ "port": "port" }), "port", Some("port"));
        assert_key(json!({ "port": { "@id": "port" } }), "port", Some("port"));
        assert_key(json!({ "port": {} }), "port", Some("port"));
        assert_key(
            json!({ "cfg:port": "cfg:port", "cfg": "https://example.com/config#" }),
            "cfg:port",
            Some("port"),
        );
    }

    // A key can only use a prefix that's allowed to be one, but a term isn't checked
    #[test]
    fn applies_any_prefix_with_an_iri_to_a_term_without_an_id() {
        let cfg = json!({ "@id": "https://example.com/config#" });

        for definition in [
            json!({ "@type": "http://www.w3.org/2001/XMLSchema#integer" }),
            json!({ "@id": "cfg:port" }),
            json!("cfg:port"),
        ] {
            for context in [
                json!({ "cfg": cfg, "cfg:port": definition }),
                json!({ "cfg:port": definition, "cfg": cfg }),
                json!([{ "cfg": cfg }, { "cfg:port": definition }]),
            ] {
                assert_key(context.clone(), "cfg:port", Some("port"));
                // A key that isn't a term still can't use the prefix
                assert_key(context, "cfg:host", Some("cfg:host"));
            }
        }

        for (cfg, expected) in [
            (json!("https://schema.org"), "https://schema.orgport"),
            (
                json!({ "@id": "https://schema.org/", "@prefix": false }),
                "https://schema.org/port",
            ),
        ] {
            assert_key(
                json!({ "cfg": cfg, "cfg:port": {} }),
                "cfg:port",
                Some(expected),
            );
        }

        // Neither has an IRI
        for cfg in [json!(null), json!("@type")] {
            assert_key(
                json!({ "cfg": cfg, "cfg:port": {} }),
                "cfg:port",
                Some("cfg:port"),
            );
        }
    }

    #[test]
    fn limits_how_many_terms_refer_to_each_other() {
        // Each is written before the one it refers to
        let create_context = |count: usize| {
            let mut context = serde_json::Map::new();

            for index in 0..count - 1 {
                context.insert(format!("t{index}"), json!(format!("t{}", index + 1)));
            }

            context.insert(format!("t{}", count - 1), json!("port"));

            Value::Object(context)
        };

        assert_key(create_context(128), "t0", Some("port"));

        for count in [129, 5000] {
            assert_context_error(
                create_context(count),
                ".t128",
                "the term `t128` is in a chain of more than 128 terms, each referring to the next",
            );
        }
    }

    #[test]
    fn errors_for_a_cycle() {
        assert_context_error(
            json!({ "a": "b", "b": "a" }),
            ".a",
            "the term `a` refers to itself, through `a` -> `b` -> `a`",
        );
        assert_context_error(
            json!({ "a": "a:x" }),
            ".a",
            "the term `a` refers to itself, through `a` -> `a`",
        );
        // Only the terms of the cycle are named
        assert_context_error(
            json!({ "x": "a", "a": "b:y", "b": "a" }),
            ".a",
            "the term `a` refers to itself, through `a` -> `b` -> `a`",
        );
    }

    #[test]
    fn errors_for_a_redefined_iri() {
        for (term, id) in [
            ("https://schema.org/name", "https://example.com/config#name"),
            ("cfg:port", "https://example.com/config#host"),
            ("cfg:port", "@type"),
            ("a/b", "port"),
        ] {
            assert_context_error(
                json!({ "cfg": "https://example.com/config#", term: id }),
                &format!(".{term}"),
                &format!(
                    "a term with a `:` or `/` must keep its own IRI, so `{term}` can't be redefined as `{id}`"
                ),
            );
        }

        let context = json!({
            "cfg": "https://example.com/config#",
            "cfg:port": "https://example.com/config#port",
            "a/b": "https://example.com/config#a/b",
            ":x": "host",
            "y:": "host",
        });

        assert_key(context.clone(), "cfg:port", Some("port"));
        assert_key(context.clone(), "a/b", Some("a/b"));
        assert_key(context.clone(), ":x", Some("host"));
        assert_key(context, "y:", Some("host"));

        // Written before the prefix that its IRI is checked with
        assert_key(
            json!({
                "cfg:port": "https://example.com/config#port",
                "cfg": "https://example.com/config#",
            }),
            "cfg:port",
            Some("port"),
        );
        // It's checked as a key is resolved, which can't use this prefix
        assert_context_error(
            json!({
                "cfg": { "@id": "https://example.com/config#" },
                "cfg:port": "https://example.com/config#port",
            }),
            ".cfg:port",
            "a term with a `:` or `/` must keep its own IRI, so `cfg:port` can't be redefined as `https://example.com/config#port`",
        );
    }

    #[test]
    fn supports_the_version() {
        assert_key(json!({ "@version": 1.1 }), "port", Some("port"));

        for version in [json!(1.0), json!("1.1"), json!(null)] {
            assert_context_error(
                json!({ "@version": version }),
                ".@version",
                "`@version` must be the number `1.1`",
            );
        }
    }

    #[test]
    fn resolves_the_vocabulary_with_the_context_so_far() {
        assert_key(
            json!([
                { "cfg": "https://example.com/config#" },
                { "@vocab": "https://schema.org/" },
                { "@vocab": "cfg:sub-" },
            ]),
            "port",
            Some("sub-port"),
        );
        // Terms are resolved with it, wherever it's written
        assert_key(
            json!({ "listen": "port", "@vocab": "https://schema.org/" }),
            "listen",
            Some("https://schema.org/port"),
        );

        for vocab in [json!(""), json!("schema"), json!("@type"), json!(1)] {
            assert_context_error(
                json!({ "@vocab": vocab }),
                ".@vocab",
                "`@vocab` must be null, or an absolute or prefixed IRI",
            );
        }
    }

    // Even when an earlier context also defines it
    #[test]
    fn errors_for_a_vocabulary_prefixed_by_its_own_context() {
        let message = "the prefix `cfg` must be defined by an earlier context, as `@vocab` is resolved before the terms of its own";
        let context = json!({ "@vocab": "cfg:", "cfg": "https://example.com/config#" });

        assert_context_error(context.clone(), ".@vocab", message);
        assert_context_error(
            json!([{ "cfg": "https://schema.org/" }, context]),
            "[1].@vocab",
            message,
        );

        // Neither has a prefix
        assert_key(
            json!({ "@vocab": "https://example.com/config#", "https": "host" }),
            "port",
            Some("port"),
        );
        assert_key(
            json!({ "@vocab": "_:", "_": "https://example.com/config#host" }),
            "port",
            Some("_:port"),
        );
    }

    #[test]
    fn errors_for_a_term_that_cannot_be_a_prefix() {
        for term in ["cfg:port", "a/b", ":x", "y:"] {
            for prefix in [true, false] {
                assert_context_error(
                    json!({ term: { "@prefix": prefix } }),
                    &format!(".{term}.@prefix"),
                    &format!(
                        "`@prefix` is not supported on `{term}`, as a prefix can't contain a `:` or `/`"
                    ),
                );
            }
        }

        for id in ["@id", "@type"] {
            assert_context_error(
                json!({ "key": { "@prefix": true, "@id": id } }),
                ".key.@prefix",
                "the term `key` can't be a prefix, as it's a keyword alias",
            );
            assert_key(
                json!({ "key": { "@id": id, "@prefix": false } }),
                "key",
                Some(id),
            );
        }
    }

    #[test]
    fn errors_for_an_unsupported_keyword() {
        for keyword in [
            "@base",
            "@direction",
            "@id",
            "@import",
            "@language",
            "@propagate",
            "@protected",
            "@type",
            "@foo",
            "@scope/pkg",
        ] {
            assert_context_error(
                json!({ keyword: "port" }),
                &format!(".{keyword}"),
                &format!("`{keyword}` is not supported in a context"),
            );
        }

        for keyword in [
            "@context",
            "@direction",
            "@index",
            "@language",
            "@nest",
            "@protected",
            "@reverse",
            "other",
        ] {
            assert_context_error(
                json!({ "port": { "@id": "port", keyword: "x" } }),
                &format!(".port.{keyword}"),
                &format!("`{keyword}` is not supported in a term"),
            );
        }
    }

    #[test]
    fn errors_for_an_invalid_context() {
        assert_context_error(
            json!("https://schema.org"),
            "",
            "the context `https://schema.org` must be registered with `JsonLdFormat::with_context`, as it's never fetched",
        );
        assert_context_error(
            json!([{}, "./context.jsonld"]),
            "[1]",
            "the context `./context.jsonld` must be registered with `JsonLdFormat::with_context`, as it's never fetched",
        );

        for context in [json!(1), json!(true)] {
            assert_context_error(
                context,
                "",
                "a context must be an object, an array, a URL, or null",
            );
        }
    }

    #[test]
    fn errors_for_an_invalid_term() {
        assert_context_error(json!({ "": "port" }), ".", "a term can't be empty");
        assert_context_error(
            json!({ "a": 1 }),
            ".a",
            "a term must be a string, an object, or null",
        );
        assert_context_error(
            json!({ "a": { "@id": 1 } }),
            ".a.@id",
            "`@id` must be a string or null",
        );
        assert_context_error(
            json!({ "a": { "@type": null } }),
            ".a.@type",
            "`@type` must be a string",
        );
        assert_context_error(
            json!({ "a": { "@prefix": "true" } }),
            ".a.@prefix",
            "`@prefix` must be a boolean",
        );

        for container in [
            json!("@graph"),
            json!(["@set", "@index"]),
            json!([]),
            json!(null),
        ] {
            assert_context_error(
                json!({ "a": { "@container": container } }),
                ".a.@container",
                "`@container` must be one of `@index`, `@list`, or `@set`",
            );
        }
    }

    #[test]
    fn errors_for_an_invalid_id() {
        // Neither has a meaning, and the last is dropped
        for id in ["", "@foo", "note"] {
            assert_context_error(
                json!({ "note": null, "a": id }),
                ".a",
                &format!("`{id}` must be an IRI, `@id`, or `@type`"),
            );
        }

        assert_context_error(
            json!({ "a": { "@id": "@graph" } }),
            ".a.@id",
            "the JSON-LD keyword `@graph` is not supported",
        );
        assert_context_error(
            json!({ "@vocab": null, "a": "port" }),
            ".a",
            "`port` is not defined by the context, which has no `@vocab`",
        );
    }

    // They only describe a value, which is already written as expected
    #[test]
    fn accepts_types_and_containers_without_effect() {
        let config = load::<AppConfig>(json!({
            "@context": {
                "port": { "@type": "http://www.w3.org/2001/XMLSchema#integer" },
                "labels": { "@id": "tags", "@container": "@set" },
                "matrix": { "@container": ["@list"] },
                "name": { "@type": "@id" },
            },
            "port": 80,
            "labels": ["a"],
            "matrix": [[1]],
            "name": "port",
        }));

        assert_eq!(config.port, 80);
        assert_eq!(config.tags, ["a"]);
        assert_eq!(config.matrix, [[1]]);
        assert_eq!(config.name, "port");

        // The keys within the value are still resolved
        for definition in [
            json!({ "@type": "@id" }),
            json!({ "@type": "http://www.w3.org/2001/XMLSchema#integer" }),
            json!({ "@container": "@set" }),
            json!({ "@container": "@list" }),
        ] {
            let config = load::<AppConfig>(json!({
                "@context": { "listen": "port", "server": definition, "servers": definition },
                "server": { "listen": 1 },
                "servers": [{ "listen": 2 }],
            }));

            assert_eq!(config.server.port, 1, "{definition}");
            assert_eq!(config.servers[0].port, 2, "{definition}");
        }
    }
}

mod registered_contexts {
    use super::*;

    const A: &str = "https://example.com/a.jsonld";
    const B: &str = "https://example.com/b.jsonld";
    const C: &str = "https://example.com/c.jsonld";

    /// Create a format with a document for each URL, holding the context.
    fn create_format<const N: usize>(contexts: [(&str, Value); N]) -> JsonLdFormat {
        contexts
            .into_iter()
            .fold(JsonLdFormat::new(VOCAB), |format, (url, context)| {
                format.with_context(url, json!({ "@context": context }))
            })
    }

    fn load_with(format: JsonLdFormat, document: Value) -> AppConfig {
        load_file_with(format, &document.to_string(), "code.jsonld").unwrap()
    }

    fn assert_error_with(format: JsonLdFormat, document: Value, path: &str, message: &str) {
        let (actual_path, actual_message) = load_error_with::<AppConfig>(format, document);

        assert_eq!(
            (actual_path.as_str(), actual_message.as_str()),
            (path, message)
        );
    }

    #[test]
    fn applies_at_the_root() {
        let config = load_with(
            create_format([(A, json!({ "listen": "port" }))]),
            json!({ "@context": A, "listen": 80, "server": { "listen": 81 } }),
        );

        assert_eq!(config.port, 80);
        assert_eq!(config.server.port, 81);
    }

    #[test]
    fn applies_in_an_array() {
        let context = json!({ "listen": "port", "title": "https://schema.org/name" });

        // The last definition of a term wins, wherever it's from
        let config = load_with(
            create_format([(A, context.clone())]),
            json!({ "@context": [A, { "title": "name" }], "listen": 80, "title": "app" }),
        );

        assert_eq!(config.port, 80);
        assert_eq!(config.name, "app");

        assert_error_with(
            create_format([(A, context)]),
            json!({ "@context": [{ "title": "name" }, A], "title": "app" }),
            "https://schema.org/name",
            "unknown field `https://schema.org/name`, expected one of `name`, `port`, `tags`, `matrix`, `env`, `options`, `data`, `server`, `servers`, `by_name`",
        );
    }

    #[test]
    fn applies_in_a_nested_object() {
        let config = load_with(
            create_format([(A, json!({ "listen": "port" }))]),
            json!({ "server": { "@context": A, "listen": 81 }, "port": 80 }),
        );

        assert_eq!(config.port, 80);
        assert_eq!(config.server.port, 81);

        assert_error_with(
            create_format([(A, json!({ "p": "port" }))]),
            json!({ "servers": [{ "@context": A, "p": 1 }, { "p": 2 }] }),
            "servers[1].p",
            "unknown field `p`, expected one of `port`, `host`, `env`",
        );
    }

    #[test]
    fn matches_the_exact_url() {
        let config = load_with(
            create_format([("./a.jsonld", json!({ "listen": "port" }))]),
            json!({ "@context": "./a.jsonld", "listen": 80 }),
        );

        assert_eq!(config.port, 80);

        for url in ["a.jsonld", "./A.jsonld", "./a.jsonld#", ""] {
            assert_error_with(
                create_format([("./a.jsonld", json!({}))]),
                json!({ "@context": url }),
                "@context",
                &format!(
                    "the context `{url}` must be registered with `JsonLdFormat::with_context`, as it's never fetched"
                ),
            );
        }
    }

    #[test]
    fn uses_the_last_document_of_a_url() {
        let config = load_with(
            create_format([
                (A, json!({ "listen": "name", "title": "name" })),
                (A, json!({ "listen": "port" })),
            ]),
            json!({ "@context": A, "listen": 80 }),
        );

        assert_eq!(config.port, 80);

        // Replaced, rather than merged
        assert_error_with(
            create_format([(A, json!({ "p": "port" })), (A, json!({ "@vocab": null }))]),
            json!({ "@context": A, "p": 80 }),
            "p",
            "`p` is not defined by the context, which has no `@vocab`",
        );
    }

    #[test]
    fn resets_and_sets_the_vocabulary() {
        assert_error_with(
            create_format([(A, json!(null))]),
            json!({ "@context": [{ "listen": "port" }, A], "listen": 80 }),
            "listen",
            "`listen` is not defined by the context, which has no `@vocab`",
        );

        let config = load_with(
            create_format([(A, json!({ "@vocab": "cfg:" }))]),
            json!({
                "@context": [null, { "cfg": "https://example.com/config#" }, A],
                "port": 80,
            }),
        );

        assert_eq!(config.port, 80);
    }

    #[test]
    fn refers_to_another() {
        let config = load_with(
            create_format([
                (A, json!([B, { "listen": "cfg:port" }])),
                (B, json!(C)),
                (
                    C,
                    json!({ "cfg": "https://example.com/config#", "listen": "name" }),
                ),
            ]),
            json!({ "@context": A, "listen": 80 }),
        );

        assert_eq!(config.port, 80);
    }

    #[test]
    fn supports_repeating_a_url() {
        let config = load_with(
            create_format([(A, json!({ "listen": "port" }))]),
            json!({
                "@context": [A, { "listen": "name" }, A],
                "listen": 80,
                "server": { "@context": A, "listen": 81 },
            }),
        );

        assert_eq!(config.port, 80);
        assert_eq!(config.server.port, 81);

        // Shared by two others
        let config = load_with(
            create_format([
                (A, json!([C, { "listen": "cfg:port" }])),
                (B, json!([C, { "title": "cfg:name" }])),
                (C, json!({ "cfg": "https://example.com/config#" })),
            ]),
            json!({ "@context": [A, B], "listen": 80, "title": "app" }),
        );

        assert_eq!(config.port, 80);
        assert_eq!(config.name, "app");
    }

    #[test]
    fn errors_for_a_cycle() {
        assert_error_with(
            create_format([(A, json!(A))]),
            json!({ "@context": A }),
            "@context",
            "in the context `https://example.com/a.jsonld`, at `@context`: the context `https://example.com/a.jsonld` refers to itself",
        );
        assert_error_with(
            create_format([(A, json!([{}, B])), (B, json!(A))]),
            json!({ "server": { "@context": A } }),
            "server.@context",
            "in the context `https://example.com/a.jsonld` -> `https://example.com/b.jsonld`, at `@context`: the context `https://example.com/a.jsonld` refers to itself",
        );
    }

    #[test]
    fn errors_for_an_invalid_document() {
        let message = "the document registered for the context `https://example.com/a.jsonld` must be an object with an `@context`";

        for document in [
            json!(null),
            json!("@context"),
            json!([{ "@context": {} }]),
            json!({}),
            json!({ "listen": "port" }),
        ] {
            assert_error_with(
                JsonLdFormat::new(VOCAB).with_context(A, document),
                json!({ "@context": [{}, A] }),
                "@context[1]",
                message,
            );
        }

        // It's only an error once it's used
        let config = load_with(
            JsonLdFormat::new(VOCAB).with_context(A, json!(null)),
            json!({ "port": 80 }),
        );

        assert_eq!(config.port, 80);
    }

    #[test]
    fn errors_within_a_document() {
        let format = || create_format([(A, json!([{}, { "listen": { "@id": 1 } }]))]);
        let message = "in the context `https://example.com/a.jsonld`, at `@context[1].listen.@id`: `@id` must be a string or null";

        assert_error_with(format(), json!({ "@context": A }), "@context", message);
        assert_error_with(
            format(),
            json!({ "@context": [{}, A] }),
            "@context[1]",
            message,
        );
        assert_error_with(
            format(),
            json!({ "server": { "@context": A } }),
            "server.@context",
            message,
        );
        assert_error_with(
            create_format([(A, json!(1))]),
            json!({ "@context": A }),
            "@context",
            "in the context `https://example.com/a.jsonld`, at `@context`: a context must be an object, an array, a URL, or null",
        );
    }

    // The path is of the URL in the file, and the message has the rest
    #[test]
    fn errors_within_a_document_that_another_refers_to() {
        // `C` was already applied, so it isn't where the failure is
        assert_error_with(
            create_format([
                (A, json!([C, B])),
                (B, json!({ "@protected": true })),
                (C, json!({})),
            ]),
            json!({ "@context": [{}, A] }),
            "@context[1]",
            "in the context `https://example.com/a.jsonld` -> `https://example.com/b.jsonld`, at `@context.@protected`: `@protected` is not supported in a context",
        );
        assert_error_with(
            create_format([(A, json!([{}, B]))]),
            json!({ "@context": A }),
            "@context",
            "in the context `https://example.com/a.jsonld`, at `@context[1]`: the context `https://example.com/b.jsonld` must be registered with `JsonLdFormat::with_context`, as it's never fetched",
        );
        assert_error_with(
            create_format([(A, json!(B))]).with_context(B, json!({})),
            json!({ "@context": A }),
            "@context",
            "in the context `https://example.com/a.jsonld`, at `@context`: the document registered for the context `https://example.com/b.jsonld` must be an object with an `@context`",
        );
    }
}

mod maps {
    use super::*;

    fn env(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn resolves_a_key_that_is_a_term() {
        let config = load::<AppConfig>(json!({
            "@context": { "title": "name", "NOTE": null },
            "env": { "title": "a", "NOTE": "b", "OTHER": "c" },
        }));

        assert_eq!(config.env, env(&[("name", "a"), ("OTHER", "c")]));
    }

    #[test]
    fn keeps_the_keys_of_an_index_or_json() {
        for definition in [
            json!({ "@container": "@index" }),
            json!({ "@container": ["@index"] }),
            json!({ "@type": "@json" }),
        ] {
            let config = load::<AppConfig>(json!({
                "@context": { "title": "name", "NOTE": null, "env": definition },
                "env": {
                    "title": "a",
                    "NOTE": "b",
                    "name": "c",
                    "@context": "d",
                    "@index": "e",
                    "https://example.com/config#port": "f",
                },
            }));

            assert_eq!(
                config.env,
                env(&[
                    ("title", "a"),
                    ("NOTE", "b"),
                    ("name", "c"),
                    ("@context", "d"),
                    ("@index", "e"),
                    ("https://example.com/config#port", "f"),
                ])
            );
        }
    }

    #[test]
    fn resolves_the_values_of_an_index() {
        let config = load::<AppConfig>(json!({
            "@context": { "listen": "port", "servers_by_name": { "@id": "by_name", "@container": "@index" } },
            "servers_by_name": {
                "listen": { "listen": 1 },
                "@context": { "@context": { "p": "port" }, "p": 2 },
            },
        }));

        assert_eq!(config.by_name["listen"].port, 1);
        assert_eq!(config.by_name["@context"].port, 2);

        assert_error::<AppConfig>(
            json!({
                "@context": { "by_name": { "@container": "@index" } },
                "by_name": { "a": { "@graph": [] } },
            }),
            "by_name.a.@graph",
            "the JSON-LD keyword `@graph` is not supported",
        );
    }

    // Only the keys of an object are an index's
    #[test]
    fn resolves_an_index_that_is_not_an_object() {
        let config = load::<AppConfig>(json!({
            "@context": { "listen": "port", "servers": { "@container": "@index" } },
            "servers": [{ "listen": 1 }],
        }));

        assert_eq!(config.servers[0].port, 1);
    }

    #[test]
    fn keeps_a_json_value_verbatim() {
        let data = json!({
            "title": { "title": [{ "@context": { "a": "b" }, "@graph": null }] },
        });

        let config = load::<AppConfig>(json!({
            "@context": { "title": "name", "raw": { "@id": "data", "@type": "@json" } },
            "raw": data,
        }));

        assert_eq!(json!(config.data), data);
    }

    #[test]
    fn errors_for_a_keyword() {
        assert_error::<AppConfig>(
            json!({ "env": { "@index": "a" } }),
            "env.@index",
            "the JSON-LD keyword `@index` is not supported",
        );
    }
}

mod other_vocabularies {
    use super::*;

    #[derive(Debug, Config)]
    struct FlattenedConfig {
        name: String,
        #[setting(flatten)]
        rest: BTreeMap<String, Value>,
    }

    #[derive(Debug, Config)]
    #[config(allow_unknown_fields)]
    struct AllowingConfig {
        name: String,
        port: u16,
    }

    fn document() -> Value {
        json!({
            "@context": {
                "@vocab": "https://schema.org/",
                "cfg": "https://example.com/config#",
            },
            "name": "theirs",
            "cfg:port": 80,
        })
    }

    #[test]
    fn denied_by_default() {
        let (path, message) = load_error::<AppConfig>(document());

        assert_eq!(path, "https://schema.org/name");
        assert!(
            message.starts_with(
                "unknown field `https://schema.org/name`, expected one of `name`, `port`"
            ),
            "{message}"
        );
    }

    #[test]
    fn kept_as_iris_by_a_flattened_map() {
        let config = load::<FlattenedConfig>(document());

        assert_eq!(config.name, "");
        assert_eq!(
            config.rest,
            BTreeMap::from([
                ("https://schema.org/name".into(), json!("theirs")),
                ("port".into(), json!(80)),
            ])
        );
    }

    #[test]
    fn ignored_when_allowing_unknown_fields() {
        let config = load::<AllowingConfig>(document());

        assert_eq!(config.name, "");
        assert_eq!(config.port, 80);
    }
}

mod types {
    use super::*;

    #[derive(Debug, Config)]
    struct TypedConfig {
        #[setting(rename = "@id")]
        id: String,
        #[setting(rename = "@type")]
        kind: String,
    }

    #[derive(Debug, Config, PartialEq)]
    struct GitSource {
        url: String,
    }

    #[derive(Debug, Config, PartialEq)]
    #[serde(tag = "@type")]
    enum SourceConfig {
        #[setting(default)]
        None,
        #[setting(nested)]
        Git(GitSource),
    }

    #[derive(Debug, Config)]
    struct TaggedConfig {
        #[setting(nested)]
        source: SourceConfig,
    }

    // The values aren't resolved, though both terms would match one
    #[test]
    fn reads_a_renamed_setting() {
        for (id, kind) in [("@id", "@type"), ("key", "kind")] {
            let config = load::<TypedConfig>(json!({
                "@context": { "key": "@id", "kind": "@type", "App": "https://schema.org/App" },
                id: "App",
                kind: "App",
            }));

            assert_eq!(config.id, "App");
            assert_eq!(config.kind, "App");
        }
    }

    #[test]
    fn reads_the_tag_of_an_enum() {
        for tag in ["@type", "kind"] {
            let config = load::<TaggedConfig>(json!({
                "@context": { "kind": "@type", "href": "url" },
                "source": { "href": "https://example.com", tag: "Git" },
            }));

            assert_eq!(
                config.source,
                SourceConfig::Git(GitSource {
                    url: "https://example.com".into()
                })
            );
        }
    }

    #[test]
    fn denied_when_undeclared() {
        for key in ["@id", "@type"] {
            assert_error::<ServerConfig>(
                json!({ key: "a" }),
                key,
                &format!("unknown field `{key}`, expected one of `port`, `host`, `env`"),
            );
        }
    }
}

mod errors {
    use super::*;

    fn load_with_help(code: &str) -> (String, Option<String>, Box<ParserError>) {
        let error = ConfigLoader::<AppConfig>::new()
            .add_format(JsonLdFormat::new(VOCAB))
            .code(code, "code.jsonld")
            .unwrap()
            .set_help("See the docs")
            .load()
            .err()
            .unwrap();

        let ConfigError::Parser {
            location,
            error,
            help,
        } = error
        else {
            panic!("expected a parser error, got {error:?}");
        };

        (location, help, error)
    }

    #[test]
    fn invalid_syntax() {
        let (location, help, error) = load_with_help("{\n  \"port\": x\n}");

        assert_eq!(location, "code.jsonld");
        assert_eq!(help.as_deref(), Some("See the docs"));
        assert_eq!(error.path, ".");
        assert_eq!(error.message, "expected value at line 2 column 11");
        assert_eq!(error.span.map(|span| span.offset()), Some(12));
    }

    #[test]
    fn trailing_content() {
        let (_, _, error) = load_with_help("{} x");

        assert_eq!(error.path, ".");
        assert_eq!(error.message, "trailing characters at line 1 column 4");
        assert_eq!(error.span.map(|span| span.offset()), Some(3));
    }

    // Named by the setting, as validation errors are
    #[test]
    fn invalid_type() {
        let (location, help, error) = load_with_help(
            r#"{ "@context": { "listen": "port" }, "servers": [{ "listen": "a" }] }"#,
        );

        assert_eq!(location, "code.jsonld");
        assert_eq!(help.as_deref(), Some("See the docs"));
        assert_eq!(error.path, "servers[0].port");
        assert_eq!(error.message, "invalid type: string \"a\", expected u16");
        assert_eq!(error.span, None);
    }

    // The key is parsed on its own, so a position would be within it
    #[test]
    fn invalid_map_key() {
        #[derive(Debug, Config)]
        struct NumberedConfig {
            names: BTreeMap<u16, String>,
        }

        assert_error::<NumberedConfig>(
            json!({ "names": { "70000": "a" } }),
            "names.70000",
            "invalid value: integer `70000`, expected u16",
        );
    }

    #[test]
    fn unknown_field() {
        let (_, help, error) = load_with_help(r#"{ "server": { "foo": 1 } }"#);

        assert_eq!(help.as_deref(), Some("See the docs"));
        assert_eq!(error.path, "server.foo");
        assert_eq!(
            error.message,
            "unknown field `foo`, expected one of `port`, `host`, `env`"
        );
        assert_eq!(error.span, None);
    }

    // Named by the keys as written, as they may not be of a setting
    #[test]
    fn invalid_context() {
        let (location, help, error) = load_with_help(
            r#"{ "@context": { "s": "servers" }, "s": [{}, { "@context": [{}, { "port": 1 }] }] }"#,
        );

        assert_eq!(location, "code.jsonld");
        assert_eq!(help.as_deref(), Some("See the docs"));
        assert_eq!(error.path, "s[1].@context[1].port");
        assert_eq!(error.message, "a term must be a string, an object, or null");
        assert_eq!(error.span, None);
    }
}
