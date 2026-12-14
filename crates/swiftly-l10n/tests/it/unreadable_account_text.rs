//! u7-1b: the notice for an account that could not be read exists in every language and names the server.
use swiftly_l10n::error_text::{needs_sign_in_label, unreadable_account_text};
use swiftly_l10n::{Locale, Translator};

#[test]
fn notice_names_the_server_in_every_language() {
    for (tag, word) in [("de", "Konto"), ("en", "account"), ("ru", "аккаунт")] {
        let tr = Translator::new(Locale::parse(tag));
        let text = unreadable_account_text(&tr, "Emby");
        assert!(
            text.contains("Emby") && text.contains(word),
            "{tag}: {text}"
        );
        assert!(!text.contains("%@"), "{tag}: placeholder left in {text}");
        if tag != "de" {
            assert_ne!(
                needs_sign_in_label(&tr),
                "Neu anmelden nötig",
                "{tag} not translated"
            );
        }
    }
}
