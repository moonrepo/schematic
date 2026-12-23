use super::create_span;
use crate::config::error::ConfigError;
use crate::config::parser::ParserError;
use crate::config::source::*;
use miette::NamedSource;
use serde::de::DeserializeOwned;
use std::path::Path;

pub(super) fn prepare_content(source: &Source, content: &str) -> Result<String, ConfigError> {
    let mut content = String::from(content);

    json_strip_comments::strip(&mut content).map_err(|error| {
        ConfigError::JsonStripCommentsFailed {
            file: source.get_file_name().to_owned(),
            error: Box::new(error),
        }
    })?;

    // A file of only whitespace or comments is empty, like it is for other formats
    if content.trim().is_empty() {
        content = String::from("{}");
    }

    Ok(content)
}

#[derive(Default)]
pub struct JsonFormat {}

impl<T: DeserializeOwned> SourceFormat<T> for JsonFormat {
    fn should_parse(&self, source: &Source) -> bool {
        source
            .get_file_ext()
            .is_some_and(|ext| ext == "json" || ext == "jsonc")
    }

    fn parse(
        &self,
        source: &Source,
        content: &str,
        _cache_path: Option<&Path>,
    ) -> Result<T, ConfigError> {
        let content = prepare_content(source, content)?;

        let de = &mut serde_json::Deserializer::from_str(&content);

        let result: T = serde_path_to_error::deserialize(de).map_err(|error| ParserError {
            content: NamedSource::new(source.get_file_name(), content.to_owned()),
            path: error.path().to_string(),
            span: Some(create_span(
                &content,
                error.inner().line(),
                error.inner().column(),
            )),
            message: error.inner().to_string(),
        })?;

        Ok(result)
    }
}
