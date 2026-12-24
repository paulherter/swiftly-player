//! Clearing the Seerr passwords of earlier versions that belong to no signed-in account. The vault is a replica.

use std::cell::{Cell, RefCell};

use swiftly_seerr::{
    PasswordOwner, PasswordVault, clear_stray_passwords, legacy_password_slot, password_slot,
    session_slot,
};

const HOME: &str = "https://media.example";

#[derive(Default)]
struct Vault {
    names: RefCell<Vec<String>>,
    unreadable: bool,
    stuck: Cell<bool>,
    cleared: Cell<bool>,
    listed: Cell<u32>,
}

impl Vault {
    fn with(names: &[String]) -> Self {
        Self {
            names: RefCell::new(names.to_vec()),
            ..Self::default()
        }
    }
    fn left(&self) -> Vec<String> {
        self.names.borrow().clone()
    }
}

impl PasswordVault for Vault {
    fn cleared(&self) -> bool {
        self.cleared.get()
    }
    fn set_cleared(&self) {
        self.cleared.set(true);
    }
    fn names(&self) -> Option<Vec<String>> {
        self.listed.set(self.listed.get() + 1);
        (!self.unreadable).then(|| self.left())
    }
    fn remove(&self, name: &str) -> bool {
        if !self.stuck.get() {
            self.names.borrow_mut().retain(|n| n != name);
        }
        !self.stuck.get()
    }
}

fn owner(server: &str, user: &str) -> PasswordOwner {
    PasswordOwner {
        server: server.into(),
        user: user.into(),
    }
}

fn anna() -> Option<Vec<PasswordOwner>> {
    Some(vec![owner(HOME, "Anna")])
}

/// Somebody else's password goes, the accounts' own ones stay, also of an account that is not the active one.
#[test]
fn a_strange_password_goes_and_every_own_one_stays() {
    let own = [
        password_slot(HOME, "Anna"),
        password_slot("https://two.example", "ben"),
    ];
    let mut names = own.to_vec();
    names.push(password_slot(HOME, "somebody"));
    names.push(password_slot("https://two.example", "Anna"));
    let vault = Vault::with(&names);
    let accounts = Some(vec![
        owner(HOME, "Anna"),
        owner("https://two.example", "ben"),
    ]);
    assert!(clear_stray_passwords(&vault, || accounts));
    assert_eq!(vault.left(), own);
}

/// Case, blanks and a closing slash do not make an own password a strange one.
#[test]
fn another_spelling_of_the_own_account_stays() {
    let names = [
        password_slot("https://Media.example/", "anna"),
        format!("seerr|{HOME}|Anna|passwort"),
    ];
    let vault = Vault::with(&names);
    assert!(clear_stray_passwords(&vault, || Some(vec![owner(
        "https://media.EXAMPLE/",
        " Anna "
    )])));
    assert_eq!(vault.left(), names);
}

/// A name with the separator in it is still one name.
#[test]
fn a_name_with_a_bar_is_compared_whole() {
    let names = [password_slot(HOME, "an|na"), password_slot(HOME, "an")];
    let vault = Vault::with(&names);
    assert!(clear_stray_passwords(&vault, || Some(vec![owner(
        HOME, "an|na"
    )])));
    assert_eq!(vault.left(), names[..1]);
}

/// The first version's password per server stays with a server in use and goes with one nobody is signed in to.
#[test]
fn the_password_per_server_goes_only_without_an_account_there() {
    let names = [
        legacy_password_slot(HOME),
        legacy_password_slot("https://gone.example"),
    ];
    let vault = Vault::with(&names);
    assert!(clear_stray_passwords(&vault, anna));
    assert_eq!(vault.left(), names[..1]);
}

/// Entries without our prefix, and what else Seerr keeps, are never touched.
#[test]
fn foreign_entries_and_sessions_are_never_touched() {
    let names = [
        "konten".to_owned(),
        "passwort".into(),
        format!("other|{HOME}|somebody|passwort"),
        format!("xseerr|{HOME}|somebody|passwort"),
        format!("Seerr|{HOME}|somebody|passwort"),
        format!("seerrServer|{HOME}|passwort"),
        format!("seerr|{HOME}|somebody|passwort#1"),
        format!("seerr|{HOME}"),
        "seerr|passwort".into(),
        session_slot(HOME, "somebody"),
    ];
    let vault = Vault::with(&names);
    assert!(clear_stray_passwords(&vault, anna));
    assert_eq!(vault.left(), names);
}

/// A store that cannot list its names loses nothing and is asked again at the next start.
#[test]
fn unreadable_names_remove_nothing() {
    let names = [password_slot(HOME, "somebody")];
    let vault = Vault {
        unreadable: true,
        ..Vault::with(&names)
    };
    assert!(!clear_stray_passwords(&vault, anna));
    assert_eq!(vault.left(), names);
    assert!(!vault.cleared.get());
}

/// Accounts that cannot be read are not "no accounts".
#[test]
fn unreadable_accounts_remove_nothing() {
    let names = [password_slot(HOME, "somebody"), password_slot(HOME, "anna")];
    let vault = Vault::with(&names);
    assert!(!clear_stray_passwords(&vault, || None));
    assert_eq!(vault.left(), names);
    assert!(!vault.cleared.get());
}

/// Nobody signed in: nothing goes, the next start with an account does it.
#[test]
fn an_empty_account_list_removes_nothing() {
    let names = [password_slot(HOME, "somebody"), password_slot(HOME, "anna")];
    let vault = Vault::with(&names);
    assert!(!clear_stray_passwords(&vault, || Some(vec![])));
    assert_eq!(vault.left(), names);
    assert!(clear_stray_passwords(&vault, anna));
    assert_eq!(vault.left(), names[1..]);
}

/// One account whose name or address is unknown stops the whole round.
#[test]
fn an_account_without_a_name_or_address_removes_nothing() {
    for odd in [owner(HOME, " "), owner("/", "ben")] {
        let names = [password_slot(HOME, "somebody")];
        let vault = Vault::with(&names);
        assert!(!clear_stray_passwords(&vault, || Some(vec![
            owner(HOME, "Anna"),
            odd
        ])));
        assert_eq!(vault.left(), names);
    }
}

/// A removal that failed is tried again; once all is gone the store is never listed again.
#[test]
fn it_repeats_until_done_and_then_never_again() {
    let vault = Vault::with(&[password_slot(HOME, "somebody")]);
    vault.stuck.set(true);
    assert!(!clear_stray_passwords(&vault, anna));
    assert!(!vault.cleared.get());
    vault.stuck.set(false);
    assert!(clear_stray_passwords(&vault, anna));
    assert!(vault.left().is_empty());
    vault
        .names
        .borrow_mut()
        .push(password_slot(HOME, "somebody"));
    assert!(clear_stray_passwords(&vault, || panic!("asked again")));
    assert_eq!(vault.listed.get(), 2);
    assert_eq!(vault.left().len(), 1);
}

/// The names are listed before the accounts are read: a sign-in in between keeps its password.
#[test]
fn a_sign_in_meanwhile_keeps_its_password() {
    let vault = Vault::with(&[password_slot(HOME, "somebody")]);
    let accounts = || {
        vault.names.borrow_mut().push(password_slot(HOME, "late"));
        anna()
    };
    assert!(clear_stray_passwords(&vault, accounts));
    assert_eq!(vault.left(), [password_slot(HOME, "late")]);
}
