//! A disk cache of model answers, so a re-run costs ₹0.
//!
//! # Key
//! `dir/<hex>.json`, where `hex` is [`ChatRequest::cache_key`]: the sha256 of
//! the whole request (model, messages, max tokens, temperature, reasoning
//! effort, seed). Same request → same file; change anything → new file.
//!
//! # File
//! ```json
//! {"request": {...}, "response": {"content": "...", "tokens_in": 120,
//!  "tokens_out": 85, "ms": 412.3, "cached": false}}
//! ```
//!
//! The request is stored only so a person can see what a file answers; reads
//! use `response` alone. On a hit the response comes back with
//! `cached = true` and the `ms` of the original call.
//!
//! # Failure handling
//! - A file is written to a temp name in the same folder, then renamed over
//!   the target. Rename is atomic on one file system, so a crash leaves
//!   either no file or a whole file, never half of one.
//! - A file that can't be read or parsed is treated as a miss and is
//!   overwritten by the fresh answer.
//! - If writing fails (disk full, read-only folder) we log a warning and
//!   still return the answer: it was paid for, so dropping it would be worse.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::client::LlmClient;
use crate::error::LlmError;
use crate::types::{ChatRequest, ChatResponse};

/// Wraps a client and stores every answer on disk.
#[derive(Debug)]
pub struct CachedClient<C> {
    inner: C,
    dir: PathBuf,
    tmp_counter: AtomicU64,
}

impl<C> CachedClient<C> {
    /// Cache answers from `inner` under `dir`. The folder is created on the
    /// first write, so this cannot fail.
    pub fn new(inner: C, dir: PathBuf) -> Self {
        Self {
            inner,
            dir,
            tmp_counter: AtomicU64::new(0),
        }
    }

    /// The wrapped client.
    pub fn inner(&self) -> &C {
        &self.inner
    }

    /// The cache folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Where the answer to `req` is (or would be) stored.
    pub fn path_for(&self, req: &ChatRequest) -> PathBuf {
        self.dir.join(format!("{}.json", req.cache_key()))
    }

    async fn read(&self, path: &Path) -> Option<ChatResponse> {
        let text = match tokio::fs::read_to_string(path).await {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "cache read failed; treating as a miss");
                return None;
            }
        };
        match serde_json::from_str::<CacheEntry>(&text) {
            Ok(entry) => Some(entry.response),
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "corrupt cache file; treating as a miss");
                None
            }
        }
    }

    async fn write(
        &self,
        path: &Path,
        req: &ChatRequest,
        resp: &ChatResponse,
    ) -> std::io::Result<()> {
        let entry = CacheEntryRef {
            request: req,
            response: resp,
        };
        let bytes = serde_json::to_vec_pretty(&entry).map_err(std::io::Error::other)?;
        tokio::fs::create_dir_all(&self.dir).await?;
        let n = self.tmp_counter.fetch_add(1, Ordering::Relaxed);
        let tmp = self.dir.join(format!(
            ".{}.{}.{n}.tmp",
            req.cache_key(),
            std::process::id()
        ));
        if let Err(e) = tokio::fs::write(&tmp, &bytes).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e);
        }
        if let Err(e) = tokio::fs::rename(&tmp, path).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e);
        }
        Ok(())
    }
}

impl<C: LlmClient> LlmClient for CachedClient<C> {
    /// Return the stored answer if there is one, else ask `inner` and store it.
    ///
    /// # Errors
    /// Only errors from the inner client. Cache read and write problems are
    /// logged and never fail the call.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let path = self.path_for(req);
        if let Some(mut hit) = self.read(&path).await {
            hit.cached = true;
            tracing::debug!(model = %req.model, path = %path.display(), "cache hit");
            return Ok(hit);
        }
        let mut resp = self.inner.chat(req).await?;
        resp.cached = false;
        if let Err(e) = self.write(&path, req, &resp).await {
            tracing::warn!(path = %path.display(), error = %e, "could not write cache file; answer kept in memory only");
        }
        Ok(resp)
    }
}

#[derive(Serialize)]
struct CacheEntryRef<'a> {
    request: &'a ChatRequest,
    response: &'a ChatResponse,
}

#[derive(Deserialize)]
struct CacheEntry {
    response: ChatResponse,
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
