use super::merger::MergeError;
use super::parser::ParserError;
#[cfg(feature = "validate")]
use super::validator::ValidatorError;
use miette::Diagnostic;
use starbase_styles::{Style, Stylize};
use std::fmt::Display;
use std::path::PathBuf;
use thiserror::Error;

/// All configuration based errors.
#[derive(Error, Debug, Diagnostic)]
pub enum ConfigError {
    #[error(transparent)]
    Handler(#[from] Box<HandlerError>),

    #[error(transparent)]
    Merge(#[from] Box<MergeError>),

    #[diagnostic(code(config::enums::invalid_fallback))]
    #[error("Invalid fallback variant {}, unable to parse type.", .0.style(Style::Symbol))]
    EnumInvalidFallback(String),

    #[diagnostic(code(config::enums::unknown_variant))]
    #[error("Unknown enum variant {}.", .0.style(Style::Id))]
    EnumUnknownVariant(String),

    #[diagnostic(code(config::extends::cycle))]
    #[error(
        "Unable to extend, as the sources form a cycle: {}.",
        .0.iter().map(|location| location.style(Style::File)).collect::<Vec<_>>().join(" → ")
    )]
    ExtendsCycle(Vec<String>),

    #[diagnostic(code(config::extends::no_source_code))]
    #[error("Unable to extend, expected a file path or secure URL.")]
    ExtendsFromNoCode,

    #[diagnostic(code(config::extends::only_parent_file))]
    #[error(
        "Extending from a file is only allowed if the parent source is also a file, or a partial in memory."
    )]
    ExtendsFromParentFileOnly,

    #[diagnostic(code(config::transform::failed))]
    #[error("Failed to transform {}. {error}", .path.style(Style::Id))]
    TransformFailed {
        /// The setting that was transformed, like `port`, or `File.path` for
        /// a field of a named variant.
        path: String,
        error: String,
    },

    #[diagnostic(code(config::url::https_only))]
    #[error("Only secure URLs are allowed, received {}.", .0.style(Style::Url))]
    HttpsOnly(String),

    #[diagnostic(code(config::code::invalid))]
    #[error("Invalid code block used as a source.")]
    InvalidCode,

    #[diagnostic(code(config::default::invalid))]
    #[error("Invalid default value for {}. {error}", .path.style(Style::Id))]
    InvalidDefaultValue {
        /// The setting the default is for, like `port`, or `File.path` for a
        /// field of a named variant.
        path: String,
        error: String,
    },

    #[diagnostic(code(config::file::invalid))]
    #[error("Invalid file path used as a source.")]
    InvalidFile,

    #[diagnostic(code(config::url::invalid))]
    #[error("Invalid URL used as a source.")]
    InvalidUrl,

    #[diagnostic(
        code(config::source::loader_only),
        help("The loader adds it as a layer when loading, so it can't be added as a source.")
    )]
    #[error("Unable to add {} as a source.", .0.style(Style::Id))]
    LoaderOnlySource(String),

    #[diagnostic(
        code(config::memory::missing_partial),
        help("Add a partial in memory with ConfigLoader::partial, which holds it.")
    )]
    #[error("Memory source {} has no partial to load.", .0.style(Style::Id))]
    MemoryWithoutPartial(String),

    #[diagnostic(code(config::file::missing), help("Is the path absolute?"))]
    #[error("File path {} does not exist.", .0.style(Style::Path))]
    MissingFile(PathBuf),

    #[diagnostic(code(config::format::no_matching))]
    #[error(
        "Unable to parse {} as there's no matching source format for extension {}.",
        .src.style(Style::Path),
        .ext.style(Style::File)
    )]
    NoMatchingFormat {
        src: String,
        ext: String,
        #[help]
        help: String,
    },

    #[diagnostic(code(config::file::read_failed))]
    #[error("Failed to read file {}.", .path.style(Style::Path))]
    ReadFileFailed {
        path: PathBuf,
        #[source]
        error: Box<std::io::Error>,
    },

    #[cfg(feature = "url")]
    #[diagnostic(code(config::url::read_failed))]
    #[error("Failed to read URL {}.", .url.style(Style::Url))]
    ReadUrlFailed {
        url: String,
        #[source]
        error: Box<ureq::Error>,
    },

    #[cfg(feature = "json")]
    #[diagnostic(code(config::json::failed))]
    #[error("Failed to strip comments from {}.", .file.style(Style::File))]
    JsonStripCommentsFailed {
        file: String,
        #[source]
        error: Box<std::io::Error>,
    },

    #[cfg(feature = "pkl")]
    #[diagnostic(code(config::pkl::failed))]
    #[error("Failed to evaluate Pkl file {}.", .path.style(Style::Path))]
    PklEvalFailed {
        path: PathBuf,
        #[source]
        error: Box<rpkl::Error>,
    },

    #[cfg(feature = "pkl")]
    #[diagnostic(code(config::pkl::file_required))]
    #[error("Pkl requires local file paths to evaluate, received a code snippet or URL.")]
    PklFileRequired,

    #[cfg(feature = "pkl")]
    #[diagnostic(code(config::pkl::binary_required))]
    #[error(
        "Pkl configuration requires the {} binary to be installed and available.\nLearn more: {}",
        "pkl".style(Style::Shell),
        "https://pkl-lang.org/main/current/pkl-cli/index.html".style(Style::Url)
    )]
    PklRequired,

    // Parser
    #[diagnostic(code(config::parse::failed))]
    #[error("Failed to parse {}.", .location.style(Style::File))]
    Parser {
        location: String,

        #[diagnostic_source]
        #[source]
        error: Box<ParserError>,

        #[help]
        help: Option<String>,
    },

    // Validator
    #[cfg(feature = "validate")]
    #[diagnostic(code(config::validate::failed))]
    #[error("Failed to validate {}.", .location.style(Style::File))]
    Validator {
        location: String,

        #[diagnostic_source]
        #[source]
        error: Box<ValidatorError>,

        #[help]
        help: Option<String>,
    },
}

impl ConfigError {
    /// An error for a source that no format parses, whose help names the
    /// feature that adds one for its extension, as none is enabled by default.
    /// JSON-LD also has to be added to the loader, as only the app knows the
    /// vocabulary it needs.
    pub(crate) fn no_matching_format(src: impl Into<String>, ext: Option<&str>) -> Self {
        let feature = match ext.unwrap_or_default() {
            "json" | "jsonc" | "jsonld" => Some(("json", cfg!(feature = "json"))),
            "pkl" => Some(("pkl", cfg!(feature = "pkl"))),
            "ron" => Some(("ron", cfg!(feature = "ron"))),
            "toml" => Some(("toml", cfg!(feature = "toml"))),
            "yaml" | "yml" => Some(("yaml", cfg!(feature = "yaml"))),
            _ => None,
        };

        let help = match (ext, feature) {
            (Some("jsonld"), Some((_, true))) => "Add a `JsonLdFormat` with `ConfigLoader::add_format`. `ConfigLoader::new` doesn't register one, as it needs your vocabulary IRI.".into(),
            (Some("jsonld"), Some((feature, false))) => format!(
                "Enable the {} feature of schematic, then add a `JsonLdFormat` with `ConfigLoader::add_format`. `ConfigLoader::new` doesn't register one, as it needs your vocabulary IRI.",
                feature.style(Style::Id)
            ),
            (_, Some((feature, false))) => format!(
                "Enable the {} feature of schematic, which adds a format for it.",
                feature.style(Style::Id)
            ),
            _ => "Is there a format registered for the file extension? `ConfigLoader::new` registers one for each format feature that's enabled.".into(),
        };

        ConfigError::NoMatchingFormat {
            src: src.into(),
            ext: ext.unwrap_or("(none)").into(),
            help,
        }
    }

    /// Return a full error string, disregarding `miette` diagnostic structure.
    /// This is extremely useful for debugging and tests, and less for application use.
    pub fn to_full_string(&self) -> String {
        let mut message = self.to_string();

        let mut push_end = || {
            if !message.ends_with('\n') {
                if !message.ends_with('.') && !message.ends_with(':') {
                    message.push('.');
                }
                message.push(' ');
            }
        };

        match self {
            #[cfg(feature = "pkl")]
            ConfigError::PklEvalFailed { error: inner, .. } => {
                push_end();
                message.push_str(&inner.to_string());
            }
            ConfigError::ReadFileFailed { error: inner, .. } => {
                push_end();
                message.push_str(&inner.to_string());
            }
            #[cfg(feature = "url")]
            ConfigError::ReadUrlFailed { error: inner, .. } => {
                push_end();
                message.push_str(&inner.to_string());
            }
            ConfigError::Parser { error: inner, .. } => {
                push_end();
                message.push_str(&inner.to_string());
            }
            #[cfg(feature = "validate")]
            ConfigError::Validator { error: inner, .. } => {
                push_end();
                for error in &inner.errors {
                    message.push_str(format!("\n  {error}").as_str());
                }
            }
            _ => {}
        };

        message.trim().to_string()
    }
}

impl From<HandlerError> for ConfigError {
    fn from(error: HandlerError) -> ConfigError {
        ConfigError::Handler(Box::new(error))
    }
}

impl From<MergeError> for ConfigError {
    fn from(error: MergeError) -> ConfigError {
        ConfigError::Merge(Box::new(error))
    }
}

impl From<ParserError> for ConfigError {
    fn from(error: ParserError) -> ConfigError {
        ConfigError::Parser {
            location: String::new(),
            error: Box::new(error),
            help: None,
        }
    }
}

/// Error for handler functions.
#[derive(Error, Debug, Diagnostic)]
#[error("{0}")]
pub struct HandlerError(pub String);

impl HandlerError {
    pub fn new<T: Display>(message: T) -> Self {
        Self(message.to_string())
    }
}
