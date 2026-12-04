use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const ZERO_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AuditRecord {
    seq: u64,
    ts: String,
    request_id: String,
    route: String,
    question_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    question_text: Option<String>,
    gate_verdict: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chemical: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crop: Option<String>,
    confidence: Option<f64>,
    inr: f64,
    latency_ms: f64,
    prev_hash: String,
    hash: String,
}

#[derive(Serialize)]
struct AuditPayload<'a> {
    seq: u64,
    ts: &'a str,
    request_id: &'a str,
    route: &'a str,
    question_sha256: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    question_text: Option<&'a str>,
    gate_verdict: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    chemical: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crop: Option<&'a str>,
    confidence: Option<f64>,
    inr: f64,
    latency_ms: f64,
    prev_hash: &'a str,
}

impl AuditRecord {
    fn payload(&self) -> AuditPayload<'_> {
        AuditPayload {
            seq: self.seq,
            ts: &self.ts,
            request_id: &self.request_id,
            route: &self.route,
            question_sha256: &self.question_sha256,
            question_text: self.question_text.as_deref(),
            gate_verdict: &self.gate_verdict,
            chemical: self.chemical.as_deref(),
            crop: self.crop.as_deref(),
            confidence: self.confidence,
            inr: self.inr,
            latency_ms: self.latency_ms,
            prev_hash: &self.prev_hash,
        }
    }
}

/// One answer to append. Request bodies and API credentials are never accepted here.
pub struct AuditEntry<'a> {
    pub request_id: &'a str,
    pub route: &'a str,
    pub question: &'a str,
    pub gate_verdict: &'a str,
    pub chemical: Option<&'a str>,
    pub crop: Option<&'a str>,
    pub confidence: Option<f64>,
    pub inr: f64,
    pub latency_ms: f64,
}

#[derive(Debug)]
pub struct VerificationError {
    pub seq: u64,
    pub reason: String,
}

impl std::fmt::Display for VerificationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "seq {}: {}", self.seq, self.reason)
    }
}

impl std::error::Error for VerificationError {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Healthy,
    Broken,
    Failed,
}

struct Inner {
    file: Option<File>,
    seq: u64,
    prev_hash: String,
    state: State,
}

/// One mutex-guarded JSONL appender and its recovered chain position.
pub struct AuditLog {
    path: PathBuf,
    store_question_text: bool,
    inner: Mutex<Inner>,
}

impl AuditLog {
    /// Open an existing verified chain or create a new one. A broken or
    /// unreadable chain produces a failed log that refuses all appends.
    pub fn open(path: &Path, store_question_text: bool) -> Self {
        let contents = match fs::read(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                return Self::unavailable(path, store_question_text, State::Broken, error);
            }
        };
        let (seq, prev_hash) = match verify_contents(&contents) {
            Ok(position) => position,
            Err(error) => {
                tracing::error!(path = %path.display(), error = %error, "audit log is broken; refusing to append");
                return Self {
                    path: path.to_path_buf(),
                    store_question_text,
                    inner: Mutex::new(Inner {
                        file: None,
                        seq: 0,
                        prev_hash: ZERO_HASH.to_owned(),
                        state: State::Broken,
                    }),
                };
            }
        };

        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            && let Err(error) = fs::create_dir_all(parent)
        {
            return Self::unavailable(path, store_question_text, State::Failed, error);
        }
        let file = match OpenOptions::new().create(true).append(true).open(path) {
            Ok(file) => file,
            Err(error) => {
                return Self::unavailable(path, store_question_text, State::Failed, error);
            }
        };
        Self {
            path: path.to_path_buf(),
            store_question_text,
            inner: Mutex::new(Inner {
                file: Some(file),
                seq,
                prev_hash,
                state: State::Healthy,
            }),
        }
    }

    fn unavailable(path: &Path, store_question_text: bool, state: State, error: io::Error) -> Self {
        tracing::error!(
            path = %path.display(),
            error = %error,
            "audit log is unavailable"
        );
        Self {
            path: path.to_path_buf(),
            store_question_text,
            inner: Mutex::new(Inner {
                file: None,
                seq: 0,
                prev_hash: ZERO_HASH.to_owned(),
                state,
            }),
        }
    }

    /// Append and flush one successful answer.
    pub fn append(&self, entry: AuditEntry<'_>) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        if inner.state != State::Healthy {
            return Err(format!(
                "audit log is not healthy ({})",
                if inner.state == State::Broken {
                    "broken"
                } else {
                    "failed"
                }
            ));
        }
        let Some(seq) = inner.seq.checked_add(1) else {
            inner.state = State::Failed;
            return Err("audit sequence overflow".into());
        };
        let mut record = AuditRecord {
            seq,
            ts: timestamp(),
            request_id: entry.request_id.to_owned(),
            route: entry.route.to_owned(),
            question_sha256: hex::encode(Sha256::digest(entry.question.as_bytes())),
            question_text: self.store_question_text.then(|| entry.question.to_owned()),
            gate_verdict: entry.gate_verdict.to_owned(),
            chemical: entry.chemical.map(str::to_owned),
            crop: entry.crop.map(str::to_owned),
            confidence: entry.confidence,
            inr: entry.inr,
            latency_ms: entry.latency_ms,
            prev_hash: inner.prev_hash.clone(),
            hash: String::new(),
        };
        record.hash = hash_payload(&record).map_err(|error| {
            inner.state = State::Failed;
            format!("serializing audit record: {error}")
        })?;
        let mut line = serde_json::to_vec(&record).map_err(|error| {
            inner.state = State::Failed;
            format!("serializing audit record: {error}")
        })?;
        line.push(b'\n');
        let result = inner
            .file
            .as_mut()
            .ok_or_else(|| "audit log has no open file".to_owned())
            .and_then(|file| {
                file.write_all(&line)
                    .and_then(|()| file.flush())
                    .map_err(|error| format!("writing {}: {error}", self.path.display()))
            });
        if let Err(error) = result {
            inner.state = State::Failed;
            return Err(error);
        }
        inner.seq = seq;
        inner.prev_hash = record.hash;
        Ok(())
    }

    /// Whether the appender can still safely accept records.
    pub fn is_healthy(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .state
            == State::Healthy
    }
}

/// Verify every JSONL record and return its count.
pub fn verify(path: &Path) -> Result<u64, VerificationError> {
    let contents = fs::read(path).map_err(|error| VerificationError {
        seq: 1,
        reason: format!("cannot read {}: {error}", path.display()),
    })?;
    verify_contents(&contents).map(|(seq, _)| seq)
}

fn verify_contents(contents: &[u8]) -> Result<(u64, String), VerificationError> {
    if contents.is_empty() {
        return Ok((0, ZERO_HASH.to_owned()));
    }
    if contents.last() != Some(&b'\n') {
        return Err(VerificationError {
            seq: contents.iter().filter(|byte| **byte == b'\n').count() as u64 + 1,
            reason: "unterminated final record".into(),
        });
    }
    let mut previous_hash = ZERO_HASH.to_owned();
    let mut count = 0_u64;
    for line in contents[..contents.len() - 1].split(|byte| *byte == b'\n') {
        count += 1;
        let record: AuditRecord =
            serde_json::from_slice(line).map_err(|error| VerificationError {
                seq: count,
                reason: format!("invalid JSON record: {error}"),
            })?;
        if record.seq != count {
            return Err(VerificationError {
                seq: count,
                reason: format!("expected sequence {count}, found {}", record.seq),
            });
        }
        if record.prev_hash != previous_hash {
            return Err(VerificationError {
                seq: count,
                reason: "previous hash does not match".into(),
            });
        }
        let expected = hash_payload(&record).map_err(|error| VerificationError {
            seq: count,
            reason: format!("cannot canonicalize record: {error}"),
        })?;
        if record.hash != expected {
            return Err(VerificationError {
                seq: count,
                reason: "record hash does not match".into(),
            });
        }
        previous_hash = record.hash;
    }
    Ok((count, previous_hash))
}

fn hash_payload(record: &AuditRecord) -> Result<String, serde_json::Error> {
    let canonical = serde_json::to_vec(&record.payload())?;
    let mut digest = Sha256::new();
    digest.update(record.prev_hash.as_bytes());
    digest.update(b"\n");
    digest.update(canonical);
    Ok(hex::encode(digest.finalize()))
}

fn timestamp() -> String {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = elapsed.as_secs();
    let days = (seconds / 86_400) as i64;
    let day_seconds = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        day_seconds / 3_600,
        day_seconds % 3_600 / 60,
        day_seconds % 60,
        elapsed.subsec_millis()
    )
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(question: &str) -> AuditEntry<'_> {
        AuditEntry {
            request_id: "req-1",
            route: "Easy",
            question,
            gate_verdict: "none",
            chemical: None,
            crop: None,
            confidence: Some(0.9),
            inr: 0.01,
            latency_ms: 12.0,
        }
    }

    fn lines(path: &Path) -> Vec<AuditRecord> {
        fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn verifies_a_chain_after_multiple_appends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.jsonl");
        let log = AuditLog::open(&path, false);
        for question in ["one", "two", "three"] {
            log.append(entry(question)).unwrap();
        }
        assert_eq!(verify(&path).unwrap(), 3);
    }

    #[test]
    fn detects_a_flipped_byte_at_its_record() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.jsonl");
        AuditLog::open(&path, false).append(entry("one")).unwrap();
        let mut contents = fs::read(&path).unwrap();
        let offset = contents
            .windows(b"question_sha256".len())
            .position(|window| window == b"question_sha256")
            .unwrap()
            + b"question_sha256\":\"".len();
        contents[offset] = if contents[offset] == b'0' { b'1' } else { b'0' };
        fs::write(&path, contents).unwrap();
        assert_eq!(verify(&path).unwrap_err().seq, 1);
    }

    #[test]
    fn detects_a_deleted_middle_record_at_the_gap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.jsonl");
        let log = AuditLog::open(&path, false);
        for question in ["one", "two", "three"] {
            log.append(entry(question)).unwrap();
        }
        let records = lines(&path);
        let contents = format!(
            "{}\n{}\n",
            serde_json::to_string(&records[0]).unwrap(),
            serde_json::to_string(&records[2]).unwrap()
        );
        fs::write(&path, contents).unwrap();
        assert_eq!(verify(&path).unwrap_err().seq, 2);
    }

    #[test]
    fn detects_reordered_records_at_the_first_position() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.jsonl");
        let log = AuditLog::open(&path, false);
        log.append(entry("one")).unwrap();
        log.append(entry("two")).unwrap();
        let mut records = lines(&path);
        records.swap(0, 1);
        fs::write(
            &path,
            records
                .iter()
                .map(|record| serde_json::to_string(record).unwrap())
                .collect::<Vec<_>>()
                .join("\n")
                + "\n",
        )
        .unwrap();
        assert_eq!(verify(&path).unwrap_err().seq, 1);
    }

    #[test]
    fn restart_continues_the_sequence_and_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.jsonl");
        AuditLog::open(&path, false).append(entry("one")).unwrap();
        let previous = lines(&path).pop().unwrap().hash;
        AuditLog::open(&path, false).append(entry("two")).unwrap();
        let records = lines(&path);
        assert_eq!(records[1].seq, 2);
        assert_eq!(records[1].prev_hash, previous);
        assert_eq!(verify(&path).unwrap(), 2);
    }

    #[test]
    fn a_corrupt_tail_refuses_to_append() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.jsonl");
        AuditLog::open(&path, false).append(entry("one")).unwrap();
        let mut contents = fs::read(&path).unwrap();
        contents.extend_from_slice(b"{bad}\n");
        fs::write(&path, &contents).unwrap();
        let broken = AuditLog::open(&path, false);
        assert!(!broken.is_healthy());
        assert!(broken.append(entry("two")).is_err());
        assert_eq!(fs::read(&path).unwrap(), contents);
    }

    #[test]
    fn question_text_is_not_stored_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audit.jsonl");
        let question = "sensitive farmer question";
        AuditLog::open(&path, false)
            .append(entry(question))
            .unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert!(!contents.contains(question));
        assert!(contents.contains("question_sha256"));
    }

    #[test]
    fn timestamps_are_rfc3339_utc() {
        let value = timestamp();
        assert_eq!(value.len(), 24);
        assert!(value.ends_with('Z'));
        assert_eq!(&value[10..11], "T");
    }
}
