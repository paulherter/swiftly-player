//! The pictures of one server go without those of the others.
#![allow(clippy::unwrap_used)]

use std::path::Path;
use swiftly_images::{DiskCache, FolderPlate, Url, keep_pictures_of, name};

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

/// Shows a picture of each address and returns the file names.
fn show(folder: &Path, urls: &[&str]) -> Vec<String> {
    let plate = FolderPlate::new(folder, 1024 * 1024);
    let names = urls.iter().map(|u| {
        let name = name(&url(u)).unwrap();
        plate.write(b"picture", &name);
        plate.note(&name, &url(u));
        plate.note(&name, &url(u));
        name
    });
    names.collect()
}

#[test]
fn only_pictures_of_the_named_servers_stay() {
    let dir = std::env::temp_dir().join(format!("swiftly-of-a-server-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let folder = dir.join("images");
    let names = show(
        &folder,
        &[
            "https://home.example.de/Items/a/Images/Primary?tag=1&ApiKey=made-up",
            "https://away.example.de/Items/b/Images/Primary?tag=1",
            "https://shared.example.de/one/Items/c/Images/Primary?tag=1",
            "https://shared.example.de/onetwo/Items/d/Images/Primary?tag=1",
        ],
    );
    let notes = std::fs::read_to_string(dir.join("images.from")).unwrap();
    assert_eq!(notes.lines().count(), 4, "each once: {notes}");
    assert!(!notes.contains("made-up") && !notes.contains('?'));
    // One without a note: nobody knows whose it is.
    std::fs::write(folder.join("0123456789abcdef"), b"picture").unwrap();

    let left = |names: &[String]| -> Vec<bool> {
        names.iter().map(|n| folder.join(n).is_file()).collect()
    };
    let others = [
        "https://away.example.de:443/",
        "https://shared.example.de/one",
    ]
    .map(url);
    assert_eq!(keep_pictures_of(&folder, &others), 3);
    assert_eq!(left(&names), [false, true, true, false]);
    // The notes of the ones that stay are still there for the next time, in a new run too.
    assert_eq!(keep_pictures_of(&folder, &others[..1]), 1);
    assert_eq!(left(&names), [false, true, false, false]);
    assert_eq!(keep_pictures_of(&folder, &[]), 1);
    assert!(!dir.join("images.from").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
