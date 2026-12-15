//! Reads the shared motion tokens (`SwiftlyTokens.Motion.<name>`) from the Swift token source, so the tables and tests
//! that pin the desktop to the Mac resolve a token by name instead of keeping a copy of its numbers.

use std::path::PathBuf;

/// Where the shared token source lives, relative to the workspace root.
pub const TOKEN_FILE: &str = "Packages/SwiftlyDesign/Sources/SwiftlyDesign/Tokens.generated.swift";

/// A motion token as the Swift side declares it: `MotionToken(response:, damping:)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token {
    /// Seconds of the spring response.
    pub response: f64,
    /// Damping fraction (1.0 settles without overshoot).
    pub damping: f64,
}

impl Token {
    /// The spring this token means in SwiftUI (`.spring(response:dampingFraction:)`): `(stiffness, damping)`, mass 1.
    pub fn spring(self) -> (f64, f64) {
        let w = std::f64::consts::TAU / self.response;
        (w * w, 2.0 * w * self.damping)
    }
}

/// The token source file of this checkout.
pub fn token_source() -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(TOKEN_FILE)).unwrap_or_else(|e| panic!("{TOKEN_FILE}: {e}"))
}

fn number_after(text: &str, key: &str) -> Option<f64> {
    let rest = &text[text.find(key)? + key.len()..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// The token `name` inside `enum Motion` of the token source `source`; `None` when it is not declared there.
pub fn motion_token(source: &str, name: &str) -> Option<Token> {
    let from = source.find("enum Motion {")?;
    let block = &source[from..];
    let block = &block[..block.find("\n    }").unwrap_or(block.len())];
    let line = block
        .lines()
        .find(|l| l.contains(&format!("static let {name} = MotionToken(")))?;
    Some(Token {
        response: number_after(line, "response: ")?,
        damping: number_after(line, "damping: ")?,
    })
}

/// The token a Swift text names as `SwiftlyTokens.Motion.<name>`, resolved from the token source.
pub fn token_named_in(text: &str, source: &str) -> Option<Token> {
    let key = "SwiftlyTokens.Motion.";
    let rest = &text[text.find(key)? + key.len()..];
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    motion_token(source, &rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_sheet_token_from_the_real_source() {
        let t = motion_token(&token_source(), "sheet").expect("sheet");
        assert!(t.response > 0.0 && t.damping > 0.0);
        assert_eq!(
            token_named_in("x(SwiftlyTokens.Motion.sheet)", &token_source()),
            Some(t)
        );
        assert_eq!(motion_token(&token_source(), "noSuchToken"), None);
    }
}
