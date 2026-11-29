//! Finished files that no list entry claims (u2-1b).
//!
//! A broken `liste.json` can lose entries while their files stay in the downloads folder. On load the
//! platform lists the folder; this module sorts what no entry claims:
//! - `recoverable`: named `<account>-<id>.<ext>` for the signed-in account, so the id is known and the
//!   host can fetch the server item and offer the title again;
//! - `unknown`: anything else that looks like a finished media file; listed for the user to clean up.
//!
//! Nothing here deletes anything.

use std::collections::HashSet;

use crate::item::{DownloadItem, PathPart};

/// A plain file in the downloads folder as the shell lists it: its name and its size on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFile {
    /// File name in the downloads folder.
    pub name: String,
    /// Size on disk in bytes (0 when the shell could not read it).
    pub bytes: i64,
}

impl FolderFile {
    /// A listed file.
    pub fn new(name: impl Into<String>, bytes: i64) -> Self {
        Self {
            name: name.into(),
            bytes,
        }
    }
}

/// A media file whose id could be read from its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrphanFile {
    /// Server item id from the file name.
    pub id: String,
    /// File name in the downloads folder.
    pub file: String,
    /// The extension without the dot (the container).
    pub container: String,
    /// Size on disk in bytes.
    pub bytes: i64,
}

/// What the folder holds that no entry claims.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Orphans {
    /// Offer these again once the server item is known.
    pub recoverable: Vec<OrphanFile>,
    /// File names to list under "Unbekannte Dateien entfernen".
    pub unknown: Vec<String>,
}

impl Orphans {
    /// Nothing to offer or clean up.
    pub fn is_empty(&self) -> bool {
        self.recoverable.is_empty() && self.unknown.is_empty()
    }
}

/// Extensions that are never a finished media file (images, our own data, partial transfers).
const NOT_MEDIA: [&str; 8] = [
    "jpg",
    "jpeg",
    "png",
    "json",
    "tmp",
    "part",
    "untertitel",
    "txt",
];

/// Extension the transfer engines give a file that is still loading (`<file_name>.part`).
const PART_EXT: &str = "part";

/// The finished-file name a `.part` file belongs to, if `name` is one.
fn part_target(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(PART_EXT)?.strip_suffix('.')?;
    (!stem.is_empty() && !stem.starts_with('.') && !stem.contains('/')).then_some(stem)
}

/// The extension of a finished media file name, if it looks like one.
fn media_extension(name: &str) -> Option<&str> {
    if name.starts_with('.') || name.contains('/') {
        return None;
    }
    let (stem, ext) = name.rsplit_once('.')?;
    let fits = (1..=8).contains(&ext.len())
        && ext
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    (fits && !stem.is_empty() && !NOT_MEDIA.contains(&ext)).then_some(ext)
}

/// Sort the folder's file names. `claimed` are the entries of all accounts that were read;
/// `account` is the signed-in one.
pub fn find_orphans(files: &[FolderFile], claimed: &[DownloadItem], account: &str) -> Orphans {
    let taken: HashSet<String> = claimed.iter().map(DownloadItem::file_name).collect();
    let accounts: HashSet<String> = claimed.iter().map(|e| PathPart::safe(&e.account)).collect();
    let own_prefix = format!("{}-", PathPart::safe(account));
    let mut out = Orphans::default();
    for file in files {
        let name = &file.name;
        // A partial transfer: owned by a row or queue entry (any state, container known or not) it is
        // that download's resume data and is never offered; otherwise it is an unknown leftover.
        if let Some(target) = part_target(name) {
            let owned = claimed.iter().any(|e| {
                let base = e.file_name();
                let bare = format!("{}-{}", PathPart::safe(&e.account), PathPart::safe(&e.id));
                target == base || target == bare || target.starts_with(&format!("{bare}."))
            });
            if !owned {
                out.unknown.push(name.clone());
            }
            continue;
        }
        let Some(ext) = media_extension(name) else {
            continue;
        };
        if taken.contains(name) {
            continue;
        }
        let stem = &name[..name.len() - ext.len() - 1];
        match stem.strip_prefix(&own_prefix).filter(|id| !id.is_empty()) {
            Some(id) => {
                // The same title may sit under a second extension; the first one is offered.
                if !out.recoverable.iter().any(|r| r.id == id) {
                    out.recoverable.push(OrphanFile {
                        id: id.to_owned(),
                        file: name.clone(),
                        container: ext.to_owned(),
                        bytes: file.bytes,
                    });
                } else {
                    out.unknown.push(name.clone());
                }
            }
            // Another account's file whose entries are still in the list belongs to that account.
            None if accounts.iter().any(|a| stem.starts_with(&format!("{a}-"))) => {}
            None => out.unknown.push(name.clone()),
        }
    }
    out
}

/// German wording for the downloads screen (German text is the localisation key).
pub mod texts {
    /// Row and button that clean up [`super::Orphans::unknown`].
    pub const REMOVE_UNKNOWN: &str = "Unbekannte Dateien entfernen";
    /// Under the row: why the files are listed.
    pub const UNKNOWN_EXPLAIN: &str =
        "Diese Dateien liegen im Download-Ordner, aber in deiner Liste fehlt der Eintrag dazu.";
    /// Confirmation before the delete; the platform fills the count.
    pub const REMOVE_UNKNOWN_CONFIRM: &str = "%d Dateien löschen? Das geht nicht rückgängig.";
    /// Row for [`super::Orphans::recoverable`].
    pub const RECLAIM_TITLE: &str = "Fertige Downloads gefunden";
    /// Under that row.
    pub const RECLAIM_EXPLAIN: &str =
        "Die Dateien sind noch da, nur die Liste kennt sie nicht mehr.";
    /// Its button.
    pub const RECLAIM_BUTTON: &str = "Wieder aufnehmen";
}
