//! Opt-in extra libraries of `cargo xtask fixture-server` (`SWIFTLY_FIXTURE_ALL_LIBRARIES=1`): the kinds the other catalogues
//! lack, next to whatever libraries the run already has (`--big`, `--real-shapes` or plain).
//!
//! | Library | `CollectionType` | Holds | Apps |
//! |---|---|---|---|
//! | "Bücher" (`xl-books`) | `books` | two books | never show it |
//! | "Fotos" (`xl-photos`) | `photos` | two photos | never show it |
//! | "Gemischtes" (`xl-mixed`) | none, as a real mixed library | the film `m1` and the series `s1` | show it |
//! | "Heimvideos" (`xl-videos`) | `homevideos` | the clips `m3` and `m4`; left out where the run has such a library | show it |
//!
//! Without the switch nothing here answers.

use crate::fixture_server::{Reply, find, list};

fn on() -> bool {
    std::env::var("SWIFTLY_FIXTURE_ALL_LIBRARIES").is_ok_and(|v| v == "1")
}

/// Id, name and `CollectionType`.
const LIBRARIES: [(&str, &str, Option<&str>); 4] = [
    ("xl-books", "Bücher", Some("books")),
    ("xl-photos", "Fotos", Some("photos")),
    ("xl-mixed", "Gemischtes", None),
    ("xl-videos", "Heimvideos", Some("homevideos")),
];

fn view(id: &str, name: &str, kind: Option<&str>) -> String {
    let kind = kind.map_or(String::new(), |k| format!(r#","CollectionType":"{k}""#));
    format!(r#"{{"Id":"{id}","Name":"{name}","Type":"CollectionFolder"{kind}}}"#)
}

fn leaf(id: &str, name: &str, kind: &str) -> String {
    format!(
        r#"{{"Id":"{id}","Name":"{name}","Type":"{kind}","ImageTags":{{"Primary":"{id}"}},"UserData":{{"Played":false}}}}"#
    )
}

fn members(library: &str) -> Option<Vec<String>> {
    let known = |ids: [&str; 2]| ids.into_iter().filter_map(find).collect();
    Some(match library {
        "xl-books" => vec![
            leaf("xl-b1", "Ein Testbuch", "Book"),
            leaf("xl-b2", "Noch ein Testbuch", "Book"),
        ],
        "xl-photos" => vec![
            leaf("xl-f1", "Testfoto 1", "Photo"),
            leaf("xl-f2", "Testfoto 2", "Photo"),
        ],
        "xl-mixed" => known(["m1", "s1"]),
        "xl-videos" => known(["m3", "m4"]),
        _ => return None,
    })
}

fn of_types(items: Vec<String>, types: Option<&str>) -> Vec<String> {
    let Some(types) = types.filter(|t| !t.is_empty()) else {
        return items;
    };
    items
        .into_iter()
        .filter(|item| {
            types
                .split(',')
                .any(|t| item.contains(&format!(r#""Type":"{t}""#)))
        })
        .collect()
}

/// A request about one of these libraries or what is in it; `None` leaves it to the catalogue of the run.
pub(crate) fn answer(method: &str, path: &str, query: &str) -> Option<Reply> {
    (on() && method == "GET").then(|| answer_on(path, query))?
}

fn answer_on(path: &str, query: &str) -> Option<Reply> {
    let param = |k: &str| {
        query.split('&').find_map(|p| {
            p.split_once('=')
                .filter(|(n, _)| n.eq_ignore_ascii_case(k))
                .map(|(_, v)| crate::fixture_big::decode(v))
        })
    };
    let json = |body: String| Some(Reply(200, "application/json", body.into_bytes()));
    if let Some(items) = param("ParentId").as_deref().and_then(members) {
        if path.ends_with("/Resume") || path == "/Shows/NextUp" {
            return json(list(&[]));
        }
        let items = of_types(items, param("IncludeItemTypes").as_deref());
        if path.ends_with("/Items/Latest") {
            return json(format!("[{}]", items.join(",")));
        }
        return path.ends_with("/Items").then(|| json(list(&items)))?;
    }
    let (before, id) = path.rsplit_once('/')?;
    if !before.ends_with("Items") {
        return None;
    }
    let library = LIBRARIES.iter().find(|l| l.0 == id);
    let item = match library {
        Some((id, name, kind)) => Some(view(id, name, *kind)),
        None => ["xl-books", "xl-photos"]
            .into_iter()
            .filter_map(members)
            .flatten()
            .find(|item| item.contains(&format!(r#""Id":"{id}""#))),
    };
    json(item?)
}

/// The list of libraries with these ones added at its end.
pub(crate) fn with_libraries(path: &str, reply: Reply) -> Reply {
    if !on() || reply.0 != 200 || !(path.ends_with("/UserViews") || path.ends_with("/Views")) {
        return reply;
    }
    match String::from_utf8(reply.2) {
        Ok(body) => Reply(200, reply.1, added(&body).into_bytes()),
        Err(e) => Reply(200, reply.1, e.into_bytes()),
    }
}

fn added(body: &str) -> String {
    let Some((rows, _)) = body
        .strip_prefix(r#"{"Items":["#)
        .and_then(|rest| rest.rsplit_once(r#"],"TotalRecordCount""#))
    else {
        return body.to_owned();
    };
    let mut all: Vec<String> = Vec::new();
    if !rows.is_empty() {
        all.push(rows.to_owned());
    }
    let had = rows.matches(r#""Type":"CollectionFolder""#).count();
    let new: Vec<String> = LIBRARIES
        .iter()
        .filter(|l| l.2 != Some("homevideos") || !rows.contains(r#""homevideos""#))
        .map(|(id, name, kind)| view(id, name, *kind))
        .collect();
    let total = had + new.len();
    all.extend(new);
    format!(
        r#"{{"Items":[{}],"TotalRecordCount":{total}}}"#,
        all.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &str, query: &str) -> String {
        String::from_utf8(answer_on(path, query).expect("answered").2).unwrap()
    }

    #[test]
    fn the_list_of_libraries_gets_the_missing_kinds() {
        let film = view("lib-movies", "Filme", Some("movies"));
        let plain = added(&list(std::slice::from_ref(&film)));
        assert!(
            plain.contains(r#""books""#) && plain.contains(r#""photos""#),
            "{plain}"
        );
        assert!(
            plain.contains(r#""Id":"xl-videos""#) && plain.contains(r#""TotalRecordCount":5"#),
            "{plain}"
        );
        assert!(
            plain.contains(r#"{"Id":"xl-mixed","Name":"Gemischtes","Type":"CollectionFolder"}"#),
            "a mixed library has no kind: {plain}"
        );
        // A run with home videos of its own keeps those only.
        let home = view("rl-home", "Heimvideos", Some("homevideos"));
        let real = added(&list(&[film, home]));
        assert_eq!(real.matches(r#""homevideos""#).count(), 1, "{real}");
        assert!(real.contains(r#""TotalRecordCount":5"#), "{real}");
    }

    #[test]
    fn each_library_lists_and_opens_what_it_holds() {
        let books = text("/Users/u1/Items", "ParentId=xl-books");
        assert_eq!(books.matches(r#""Type":"Book""#).count(), 2, "{books}");
        assert!(text("/Items/xl-b1", "").contains("Ein Testbuch"));
        assert!(text("/Users/u1/Items/xl-mixed", "").contains("Gemischtes"));
        let mixed = text(
            "/Items",
            "ParentId=xl-mixed&IncludeItemTypes=Movie%2CSeries",
        );
        assert!(
            mixed.contains(r#""Type":"Movie""#) && mixed.contains(r#""Type":"Series""#),
            "{mixed}"
        );
        let films = text("/Items/Latest", "ParentId=xl-mixed&IncludeItemTypes=Movie");
        assert!(films.starts_with('[') && !films.contains(r#""Type":"Series""#));
        assert!(answer_on("/Items/m1", "").is_none(), "not ours");
        assert!(answer_on("/Items", "ParentId=lib-movies").is_none());
    }
}
