//! Persistence format of the download list (`liste.json`).
//!
//! The file holds a JSON array of [`DownloadItem`]s of **all** accounts. The keys are the Swift
//! `Codable` keys, absent optionals are omitted (Swift's synthesised `encodeIfPresent`), dates are
//! numbers of seconds since 2001-01-01. Behaviour of `DownloadManager.allRead/allWrite` is kept:
//! a broken list is never silently overwritten (the platform sets the file aside first), and a
//! write replaces only the current account's entries.

use crate::item::DownloadItem;

/// Result of reading the list file.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedList {
    /// The items of all accounts that could be decoded; empty if the file is missing or not a JSON array.
    /// One undecodable entry (a state a newer build wrote, a missing key) costs only that entry.
    pub items: Vec<DownloadItem>,
    /// `Some((byte count, message))` if the file exists but at least one entry, or the whole file, cannot be
    /// decoded. The platform keeps the raw bytes as `liste.defekt.json` and logs it before anything is written.
    pub broken: Option<(usize, String)>,
}

/// Decode a list file's bytes.
pub fn decode_list(bytes: &[u8]) -> Result<Vec<DownloadItem>, serde_json::Error> {
    serde_json::from_slice(bytes)
}

/// Encode a list for writing (atomic write is the platform's job).
pub fn encode_list(items: &[DownloadItem]) -> Result<Vec<u8>, serde_json::Error> {
    serde_json::to_vec(items)
}

/// `allRead`: `None` bytes mean the file does not exist.
pub fn load_list(bytes: Option<&[u8]>) -> LoadedList {
    let Some(bytes) = bytes else {
        return LoadedList {
            items: Vec::new(),
            broken: None,
        };
    };
    match decode_list(bytes) {
        Ok(items) => LoadedList {
            items,
            broken: None,
        },
        Err(e) => {
            // Not one clean array: keep every entry that decodes on its own.
            let items = match serde_json::from_slice::<Vec<serde_json::Value>>(bytes) {
                Ok(entries) => entries
                    .into_iter()
                    .filter_map(|v| serde_json::from_value::<DownloadItem>(v).ok())
                    .collect(),
                Err(_) => salvage(bytes),
            };
            LoadedList {
                items,
                broken: Some((bytes.len(), e.to_string())),
            }
        }
    }
}

/// The file is not even a JSON array (a byte of one entry broke the syntax): decode every entry that starts with
/// `{"id":"` on its own, ignoring what follows it, so one damaged entry costs only itself.
fn salvage(bytes: &[u8]) -> Vec<DownloadItem> {
    const START: &[u8] = br#"{"id":""#;
    let mut items = Vec::new();
    let mut from = 0;
    while let Some(found) = bytes[from..].windows(START.len()).position(|w| w == START) {
        let at = from + found;
        if let Some(Ok(item)) = serde_json::Deserializer::from_slice(&bytes[at..])
            .into_iter::<DownloadItem>()
            .next()
        {
            items.push(item);
        }
        from = at + START.len();
    }
    items
}

/// `allWrite`: the existing list without `account`'s entries, then the account's own entries.
pub fn merge_for_write(
    existing: Vec<DownloadItem>,
    account: &str,
    own: Vec<DownloadItem>,
) -> Vec<DownloadItem> {
    let mut all: Vec<DownloadItem> = existing
        .into_iter()
        .filter(|e| e.account != account)
        .collect();
    all.extend(own);
    all
}
