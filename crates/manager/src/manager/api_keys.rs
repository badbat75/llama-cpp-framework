//! The gateway's API key verbs of the manager (ARCHITECTURE.md, "The gateway (R11",
//! "Who writes what"): `CreateApiKey`, `ListApiKeys` and `DeleteApiKey`, plain and
//! the `As` form the bff's signed-in user calls through, over the record
//! `gateway-keys.ini` in the system config folder. The record holds each key's
//! hash only: a create answers the key text once, and nothing keeps it.

use super::service::{
    sync_dir, write_secret_file, Action, AsRequester, Authority, Manager, ManagerError, Requester,
    Resolver, ServiceControl,
};
use crate::manager::windows::SECRET_FILE_SDDL;
use pai_core::api_keys::{self as keys, Key, KeyRecord, RecordError};
use pai_core::checks::Refusal;
use pai_core::ids;
use std::io::Read;
use std::path::{Path, PathBuf};

/// One key as the list answers it: never its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKeyRow {
    pub id: String,
    pub name: String,
    /// Unix seconds of the create.
    pub created: i64,
    pub created_by: String,
}

/// The record's file name in the system config folder.
const RECORD_FILE: &str = "gateway-keys.ini";

/// The most bytes a read takes of the record: 64 records of four short lines
/// fit far inside it (a choice, not measured).
const RECORD_MAX_BYTES: u64 = 256 * 1024;

/// The record's path: the one place its name is joined to the config folder.
pub(super) fn record_path() -> PathBuf {
    crate::paths::system_config_dir().join(RECORD_FILE)
}

fn refusal(key: &'static str, values: Vec<String>) -> ManagerError {
    ManagerError::Invalid(Refusal { key, values })
}

/// A record rule refused: the field's name, never its value (a name or a hash
/// may carry a pasted key).
fn record_invalid(error: RecordError) -> ManagerError {
    refusal("api-key-record-invalid", vec![error.field.to_string()])
}

/// The record at `path` as it stands: no file is no keys. A file that cannot
/// be read whole, is larger than [`RECORD_MAX_BYTES`] or does not parse is an
/// error, never no keys.
pub(super) fn read_records(path: &Path) -> Result<Vec<KeyRecord>, ManagerError> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(ManagerError::Io(e.kind())),
    };
    let mut text = String::new();
    file.take(RECORD_MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| ManagerError::Io(e.kind()))?;
    if text.len() as u64 > RECORD_MAX_BYTES {
        return Err(record_invalid(RecordError { field: "size" }));
    }
    keys::parse_records(&text).map_err(record_invalid)
}

/// Unix seconds now, for `Created`; a clock before 1970 keeps 0.
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// `CreateApiKey(name)`: draws the key's id and its 32 secret bytes, records
    /// its hash, `name` and creator, and answers the key text once. Refused with
    /// nothing written: a caller without `configure` (plain) or a principal the
    /// bff does not vouch for as a member of `pai` (`As`), a name the rule refuses
    /// (checked before anything is drawn), a plain caller whose account name does
    /// not resolve, a record that does not parse, a record already at
    /// [`keys::MAX_KEYS`], a source that gave no bytes. Logged once, done or
    /// refused.
    ///
    /// The record is written last: if the final `sync_dir` fails after the rename,
    /// the key is listed but its text is lost, since nothing keeps it and the
    /// create answers the error.
    pub fn create_api_key<W: AsRequester>(&self, who: &W, name: &str) -> Result<Key, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Key, ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            if !keys::plain_name(name) {
                return Err(refusal("api-key-name-invalid", Vec::new()));
            }
            let created_by = self.creator(&who)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let mut records = read_records(&record_path())?;
            if records.len() >= keys::MAX_KEYS {
                return Err(refusal("api-keys-full", vec![keys::MAX_KEYS.to_string()]));
            }
            let id = self.draw_id(|id| records.iter().any(|record| record.id == id))?;
            let secret =
                (self.key_random)().ok_or_else(|| refusal("api-key-no-random", Vec::new()))?;
            let key = keys::generate(&id, &secret);
            records.push(KeyRecord {
                id,
                name: name.to_string(),
                sha256: keys::hash(key.as_str()),
                created: unix_now(),
                created_by,
            });
            self.write_records(&records)?;
            Ok(key)
        };
        let answer = run();
        let target = answer
            .as_ref()
            .ok()
            .and_then(|key| keys::key_id(key.as_str()))
            .unwrap_or("");
        self.record_action("CreateApiKey", target, Some(&who), &answer);
        answer
    }

    /// `ListApiKeys()`: each key's id, name and creator; never its hash. No
    /// record is no keys; a record that does not parse is an error. Logged like
    /// every guarded read (`read_file` logs its reads too).
    pub fn list_api_keys<W: AsRequester>(&self, who: &W) -> Result<Vec<ApiKeyRow>, ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<Vec<ApiKeyRow>, ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let records = read_records(&record_path())?;
            Ok(records
                .into_iter()
                .map(|record| ApiKeyRow {
                    id: record.id,
                    name: record.name,
                    created: record.created,
                    created_by: record.created_by,
                })
                .collect())
        };
        let answer = run();
        self.record_action("ListApiKeys", RECORD_FILE, Some(&who), &answer);
        answer
    }

    /// `DeleteApiKey(id)`: removes the key of `id` and keeps the others. An id no
    /// key holds is refused with the record's bytes kept. The same gate and log
    /// as [`Self::create_api_key`].
    pub fn delete_api_key<W: AsRequester>(&self, who: &W, id: &str) -> Result<(), ManagerError> {
        let who = who.as_requester();
        let run = || -> Result<(), ManagerError> {
            self.authorize_as(&who, Action::Configure)?;
            let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
            let mut records = read_records(&record_path())?;
            let at = records
                .iter()
                .position(|record| record.id == id)
                .ok_or_else(|| refusal("api-key-unknown", Vec::new()))?;
            records.remove(at);
            self.write_records(&records)
        };
        let answer = run();
        // The id is logged only in its own shape: the argument may be a pasted key.
        let target = if ids::is_generated_id(id) { id } else { "" };
        self.record_action("DeleteApiKey", target, Some(&who), &answer);
        answer
    }

    /// The creator a key records: the principal an `As` call vouches for, else
    /// the caller's account name as the authority reads it. Either must pass the
    /// name rule; a creator that does not makes no key.
    fn creator(&self, who: &Requester) -> Result<String, ManagerError> {
        match &who.principal {
            Some(principal) => Some(principal.0.clone()),
            None => self.authority.account_name(&who.caller),
        }
        .filter(|name| keys::plain_name(name))
        .ok_or_else(|| refusal("api-key-no-account", Vec::new()))
    }

    /// Writes the whole record of `records`: the rules first, so a record one
    /// rule refuses is never written; then the file atomically at 0600 with the
    /// protected DACL the other secret record has on Windows. The caller holds
    /// `writing`.
    fn write_records(&self, records: &[KeyRecord]) -> Result<(), ManagerError> {
        let text = keys::render_records(records).map_err(record_invalid)?;
        let dir = crate::paths::system_config_dir();
        std::fs::create_dir_all(&dir).map_err(|e| ManagerError::Io(e.kind()))?;
        write_secret_file(
            &record_path(),
            &text,
            0o600,
            None,
            Some(SECRET_FILE_SDDL),
            &*self.group,
        )
        .and_then(|()| sync_dir(&dir))
        .map_err(|e| ManagerError::Io(e.kind()))
    }
}
