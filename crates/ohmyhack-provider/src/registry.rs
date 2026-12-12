//! Provider registry keyed by stable id.

use crate::error::ProviderError;
use crate::traits::LlmProvider;
use std::collections::BTreeMap;
use std::sync::Arc;
use thiserror::Error;

/// Registry construction errors.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RegistryError {
    #[error("provider id must not be empty")]
    EmptyId,
    #[error("provider `{0}` is already registered")]
    Duplicate(String),
}

/// Deterministic collection of provider adapters.
#[derive(Debug, Default)]
pub struct ProviderRegistry {
    providers: BTreeMap<String, Arc<dyn LlmProvider>>,
}

impl ProviderRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an adapter, rejecting duplicates and empty ids.
    pub fn register(&mut self, provider: Arc<dyn LlmProvider>) -> Result<(), RegistryError> {
        let id = provider.id().trim();
        if id.is_empty() {
            return Err(RegistryError::EmptyId);
        }
        if self.providers.contains_key(id) {
            return Err(RegistryError::Duplicate(id.to_owned()));
        }
        self.providers.insert(id.to_owned(), provider);
        Ok(())
    }

    /// Looks up a provider by id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<Arc<dyn LlmProvider>> {
        self.providers.get(id).cloned()
    }

    /// Returns all providers sorted by id.
    #[must_use]
    pub fn list(&self) -> Vec<Arc<dyn LlmProvider>> {
        self.providers.values().cloned().collect()
    }

    /// Returns registered provider ids.
    #[must_use]
    pub fn ids(&self) -> Vec<String> {
        self.providers.keys().cloned().collect()
    }

    /// Number of registered providers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.providers.len()
    }

    /// Returns whether the registry is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    /// Retrieves a provider or returns a normalized not-found error.
    pub fn require(&self, id: &str) -> Result<Arc<dyn LlmProvider>, ProviderError> {
        self.get(id)
            .ok_or_else(|| ProviderError::Other(format!("provider `{id}` is not registered")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockProvider;

    #[test]
    fn duplicate_registration_is_rejected() {
        let mut registry = ProviderRegistry::new();
        registry
            .register(Arc::new(MockProvider::new("mock")))
            .unwrap();
        let error = registry
            .register(Arc::new(MockProvider::new("mock")))
            .unwrap_err();
        assert!(matches!(error, RegistryError::Duplicate(_)));
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn providers_are_listed_sorted() {
        let mut registry = ProviderRegistry::new();
        registry
            .register(Arc::new(MockProvider::new("zeta")))
            .unwrap();
        registry
            .register(Arc::new(MockProvider::new("alpha")))
            .unwrap();
        assert_eq!(registry.ids(), vec!["alpha", "zeta"]);
    }

    #[test]
    fn empty_id_is_rejected() {
        let mut registry = ProviderRegistry::new();
        let error = registry
            .register(Arc::new(MockProvider::new("  ")))
            .unwrap_err();
        assert_eq!(error, RegistryError::EmptyId);
    }
}
