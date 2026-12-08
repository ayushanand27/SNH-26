//! Async file helpers for the async CLI runners (dev checks, held-out runs,
//! edge cases), so no blocking file call runs on a tokio worker thread.

use std::path::Path;

use serde::Serialize;
use tokio::io::AsyncWriteExt as _;

/// [`tokio::fs::create_dir_all`].
pub async fn create_dir_all(path: impl AsRef<Path>) -> std::io::Result<()> {
    tokio::fs::create_dir_all(path).await
}

/// [`tokio::fs::write`].
pub async fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> std::io::Result<()> {
    tokio::fs::write(path, data).await
}

/// [`tokio::fs::read_to_string`].
pub async fn read_to_string(path: impl AsRef<Path>) -> std::io::Result<String> {
    tokio::fs::read_to_string(path).await
}

/// An append-only JSON Lines journal: one record per line, flushed after
/// each so a stopped run resumes from what is on disk.
pub struct Journal {
    file: tokio::fs::File,
}

impl Journal {
    /// Open `path` for appending, creating it if needed.
    pub async fn append(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .await?;
        Ok(Self { file })
    }

    /// Write `rec` as one JSON line and flush it.
    pub async fn push<T: Serialize>(&mut self, rec: &T) -> anyhow::Result<()> {
        let mut buf = serde_json::to_vec(rec)?;
        buf.push(b'\n');
        self.file.write_all(&buf).await?;
        self.file.flush().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn journal_appends_one_json_line_per_record() {
        let dir = std::env::temp_dir().join(format!("kr-afs-{}", std::process::id()));
        create_dir_all(&dir).await.unwrap();
        let p = dir.join("j.jsonl");
        let _ = tokio::fs::remove_file(&p).await;
        let mut j = Journal::append(&p).await.unwrap();
        j.push(&serde_json::json!({"id": "a"})).await.unwrap();
        drop(j);
        let mut j = Journal::append(&p).await.unwrap();
        j.push(&serde_json::json!({"id": "b"})).await.unwrap();
        let text = read_to_string(&p).await.unwrap();
        assert_eq!(text, "{\"id\":\"a\"}\n{\"id\":\"b\"}\n");
        write(dir.join("r.md"), "x").await.unwrap();
        assert_eq!(read_to_string(dir.join("r.md")).await.unwrap(), "x");
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}
