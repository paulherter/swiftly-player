#![no_main]
//! Store guard: the download-list decoder never panics, and a file that decodes cleanly loads exactly the same
//! entries; a damaged one loads only entries that survive a write/read round trip, and says it was damaged.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let loaded = swiftly_downloads::load_list(Some(data));
    match swiftly_downloads::decode_list(data) {
        Ok(items) => {
            assert!(loaded.broken.is_none());
            assert_eq!(items, loaded.items);
        }
        Err(_) => assert!(loaded.broken.is_some()),
    }
    let bytes = swiftly_downloads::encode_list(&loaded.items).expect("encode");
    let again = swiftly_downloads::load_list(Some(&bytes));
    assert!(again.broken.is_none());
    assert_eq!(again.items, loaded.items);
});
