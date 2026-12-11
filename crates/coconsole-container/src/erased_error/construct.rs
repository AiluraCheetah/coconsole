//! Construction of [`ErasedConstructorError`] from erased payloads: string,
//! boxed-error, dependency-failure and constructor-failure forms.

use std::sync::Arc;

use super::ErasedConstructorError;
use super::erase::ErasedDependencyFailure;
use crate::binding;

/// Rendered messages along an error's source chain, outermost first.
fn source_chain_messages(source: &Option<Arc<dyn std::error::Error + Send + Sync>>) -> Vec<String> {
    let mut messages = Vec::new();
    let mut current: Option<&(dyn std::error::Error + 'static)> =
        source.as_ref().map(|source| &**source as _);
    while let Some(cause) = current {
        messages.push(format!("{cause}"));
        current = cause.source();
    }
    messages
}

impl ErasedConstructorError {
    /// Builds the erased error from a boxed constructor/dependency payload.
    pub(crate) fn new(payload: Box<dyn core::any::Any>) -> Self {
        if let Some(message) = payload.downcast_ref::<String>() {
            return Self::from_message(message.clone());
        }
        if let Some(message) = payload.downcast_ref::<&'static str>() {
            return Self::from_message((*message).to_owned());
        }
        if payload.downcast_ref::<Self>().is_some() {
            return match payload.downcast::<Self>() {
                Ok(erased) => *erased,
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if payload.downcast_ref::<ErasedDependencyFailure>().is_some() {
            return match payload.downcast::<ErasedDependencyFailure>() {
                Ok(wrapper) => {
                    let message = format!("{wrapper}");
                    let source: Arc<dyn std::error::Error + Send + Sync> =
                        Arc::from(Box::new(*wrapper) as Box<dyn std::error::Error + Send + Sync>);
                    let source_messages = source_chain_messages(&Some(Arc::clone(&source)));
                    Self {
                        message,
                        source: Some(source),
                        source_messages,
                    }
                }
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if payload
            .downcast_ref::<binding::failure::ConstructorFailure>()
            .is_some()
        {
            return match payload.downcast::<binding::failure::ConstructorFailure>() {
                Ok(failure) => Self::from_constructor_failure(*failure),
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if payload
            .downcast_ref::<Box<dyn std::error::Error + Send + Sync>>()
            .is_some()
        {
            return match payload.downcast::<Box<dyn std::error::Error + Send + Sync>>() {
                Ok(error) => Self::from_source(*error),
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if payload
            .downcast_ref::<Box<Box<dyn std::error::Error + Send + Sync>>>()
            .is_some()
        {
            // A constructor may itself return `Box<dyn Error + Send + Sync>`
            // as its error type; the erased invoker boxes that value once
            // more, so unwrap both layers to reach the error.
            return match payload.downcast::<Box<Box<dyn std::error::Error + Send + Sync>>>() {
                Ok(error) => Self::from_source(**error),
                Err(_) => Self::from_message("constructor returned an error".to_owned()),
            };
        }
        if let Some(error) = payload.downcast_ref::<Box<dyn std::error::Error>>() {
            return Self::from_message(format!("{error}"));
        }
        if let Some(error) = payload.downcast_ref::<Box<Box<dyn std::error::Error>>>() {
            return Self::from_message(format!("{error}"));
        }
        Self::from_message("constructor returned an error".to_owned())
    }

    /// Message-only erased error (no retained source).
    pub(crate) fn from_message(message: String) -> Self {
        Self {
            message,
            source: None,
            source_messages: Vec::new(),
        }
    }

    /// Erased error retaining the boxed source and its rendered chain.
    pub(crate) fn from_source(source: Box<dyn std::error::Error + Send + Sync>) -> Self {
        let message = format!("{source}");
        let source: Arc<dyn std::error::Error + Send + Sync> = Arc::from(source);
        let source_messages = source_chain_messages(&Some(Arc::clone(&source)));
        Self {
            message,
            source: Some(source),
            source_messages,
        }
    }

    /// Erased error from a captured constructor failure.
    pub(crate) fn from_constructor_failure(failure: binding::failure::ConstructorFailure) -> Self {
        let message = format!("{failure}");
        match failure.into_send_sync_box() {
            Some(source) => {
                let source: Arc<dyn std::error::Error + Send + Sync> = Arc::from(source);
                let source_messages = source_chain_messages(&Some(Arc::clone(&source)));
                Self {
                    message,
                    source: Some(source),
                    source_messages,
                }
            }
            // The retained error is not `Send + Sync`, so it cannot cross
            // the erased boundary as a source; keep only its message.
            None => Self::from_message(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::source_chain_messages;

    #[derive(Debug)]
    struct Inner;

    impl core::fmt::Display for Inner {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str("inner")
        }
    }

    impl std::error::Error for Inner {}

    #[derive(Debug)]
    struct Outer;

    impl core::fmt::Display for Outer {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str("outer")
        }
    }

    impl std::error::Error for Outer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            static INNER: Inner = Inner;
            Some(&INNER)
        }
    }

    #[test]
    fn source_chain_messages_follow_the_whole_chain() {
        let source: Option<Arc<dyn std::error::Error + Send + Sync>> = Some(Arc::new(Outer));
        assert_eq!(
            source_chain_messages(&source),
            vec!["outer".to_string(), "inner".to_string()]
        );
        assert!(source_chain_messages(&None).is_empty());
    }
}
