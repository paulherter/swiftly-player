# What 1.1.1 left on a device

`src/update_tests.rs` and `StoredAccountsTest.kt` read these files as the new version finds them after an update (F-01).

| File | Written by |
| --- | --- |
| `apple-keychain.json` | the crates of tag `v1.1.1.1` (same accounts and downloads code as `v1.1.1`): the account entries of the keychain, one text each |
| `android-accounts.json` | the same: `konten.tresor`, decrypted |
| `liste.json` | the same: `Downloads/liste.json` |
| `settings-keys.tsv` | the same: every setting of the registry and its type |
| `android-accounts-1.0.9.json` | written by hand after `AccountBundle.swift` of `v1.0.9`; 1.1.1.1 reads this text and keeps it as it is |

Names, addresses and tokens are made up. A newer version never changes these files.
