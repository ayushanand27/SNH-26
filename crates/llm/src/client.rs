//! The one trait every model client implements.

use std::future::Future;
use std::sync::Arc;

use crate::error::LlmError;
use crate::types::{ChatRequest, ChatResponse};

/// Something that can answer a [`ChatRequest`].
///
/// Uses a native `async fn`-style method (return-position `impl Future`), not
/// the `async_trait` macro, so there is no boxing per call. The future is
/// `Send`, so calls can run on any Tokio worker thread.
///
/// Implemented by [`crate::GroqClient`], [`crate::CachedClient`],
/// [`crate::RateLimited`] and [`crate::MockClient`], and for `&C` and `Arc<C>`.
pub trait LlmClient: Send + Sync {
    /// Send one chat request and wait for the full answer.
    ///
    /// # Errors
    /// Any [`LlmError`]: see each client for which ones it returns.
    fn chat(
        &self,
        req: &ChatRequest,
    ) -> impl Future<Output = Result<ChatResponse, LlmError>> + Send;
}

impl<C: LlmClient + ?Sized> LlmClient for &C {
    fn chat(
        &self,
        req: &ChatRequest,
    ) -> impl Future<Output = Result<ChatResponse, LlmError>> + Send {
        (**self).chat(req)
    }
}

impl<C: LlmClient + ?Sized> LlmClient for Arc<C> {
    fn chat(
        &self,
        req: &ChatRequest,
    ) -> impl Future<Output = Result<ChatResponse, LlmError>> + Send {
        (**self).chat(req)
    }
}
