//! The CLDR language-name table (code, German, English, Russian name). The rows are generated data in
//! `generated/language_table.rs` (by `Tools/LanguageData/generate.swift`), looked up by ISO code, not catalogue texts.

#[path = "generated/language_table.rs"]
mod table;

pub(crate) use table::NAMES;
