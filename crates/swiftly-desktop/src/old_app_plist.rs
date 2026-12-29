//! A reader for the property list the old Linux and Windows app left behind ([`crate::old_app_tracks`]): the XML form, the
//! only one Swift's Foundation writes there. It knows tables and texts; every other value is only stepped over. Anything it
//! does not understand makes the whole file unreadable, also a file that was cut off.

use std::collections::BTreeMap;

/// Tables and lists inside each other, at most.
const DEPTH: usize = 16;

/// A value of the list.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Node {
    /// A table (`dict`).
    Table(BTreeMap<String, Node>),
    /// A text (`string`).
    Text(String),
    /// Any other kind of value.
    Other,
}

impl Node {
    /// The entry `key` of a table.
    pub(crate) fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Self::Table(all) => all.get(key),
            _ => None,
        }
    }
}

/// The value the file holds.
pub(crate) fn read(bytes: &[u8]) -> Option<Node> {
    let mut reader = Reader {
        rest: std::str::from_utf8(bytes).ok()?,
    };
    if reader.tag()? != Tag::Open("plist") {
        return None;
    }
    let first = reader.tag()?;
    let node = reader.value(first, 0)?;
    (reader.tag()? == Tag::Close("plist")).then_some(node)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tag<'a> {
    Open(&'a str),
    Close(&'a str),
    /// `<name/>`
    Empty(&'a str),
}

struct Reader<'a> {
    rest: &'a str,
}

impl<'a> Reader<'a> {
    /// The next tag; the head of the file and comments are left out.
    fn tag(&mut self) -> Option<Tag<'a>> {
        loop {
            let at = self.rest.trim_start();
            if let Some(comment) = at.strip_prefix("<!--") {
                self.rest = comment.split_once("-->")?.1;
                continue;
            }
            let (tag, rest) = at.strip_prefix('<')?.split_once('>')?;
            self.rest = rest;
            if tag.starts_with(['?', '!']) {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                return Some(Tag::Close(name.trim_end()));
            }
            let empty = tag.strip_suffix('/');
            let name = empty.unwrap_or(tag).split_whitespace().next()?;
            return Some(if empty.is_some() {
                Tag::Empty(name)
            } else {
                Tag::Open(name)
            });
        }
    }

    /// The text up to the end of the element `name`.
    fn text(&mut self, name: &str) -> Option<String> {
        let (raw, end) = self.rest.split_once("</")?;
        self.rest = end.strip_prefix(name)?.strip_prefix('>')?;
        if raw.contains('<') {
            return None;
        }
        unescaped(raw)
    }

    /// The value that begins with `tag`.
    fn value(&mut self, tag: Tag<'a>, depth: usize) -> Option<Node> {
        if depth > DEPTH {
            return None;
        }
        match tag {
            Tag::Close(_) => None,
            Tag::Empty("dict") => Some(Node::Table(BTreeMap::new())),
            Tag::Empty("string") => Some(Node::Text(String::new())),
            Tag::Empty(_) => Some(Node::Other),
            Tag::Open("dict") => {
                let mut all = BTreeMap::new();
                loop {
                    match self.tag()? {
                        Tag::Close("dict") => return Some(Node::Table(all)),
                        Tag::Open("key") => {}
                        _ => return None,
                    }
                    let key = self.text("key")?;
                    let first = self.tag()?;
                    all.insert(key, self.value(first, depth + 1)?);
                }
            }
            Tag::Open("array") => loop {
                match self.tag()? {
                    Tag::Close("array") => return Some(Node::Other),
                    first => {
                        self.value(first, depth + 1)?;
                    }
                }
            },
            Tag::Open("string") => self.text("string").map(Node::Text),
            Tag::Open(name) => self.text(name).map(|_| Node::Other),
        }
    }
}

/// `&amp;` and the like as the characters they stand for.
fn unescaped(raw: &str) -> Option<String> {
    let mut parts = raw.split('&');
    let mut out = parts.next()?.to_owned();
    for part in parts {
        let (name, rest) = part.split_once(';')?;
        out.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = name.strip_prefix('#')?;
                let code = match code.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => code.parse::<u32>(),
                };
                char::from_u32(code.ok()?)?
            }
        });
        out.push_str(rest);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Foundation writes it (`CFPropertyListCreateData`, XML form).
    const FILE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
\t<key>flags</key>
\t<array>
\t\t<true/>
\t\t<integer>3</integer>
\t\t<dict>
\t\t\t<key>a</key>
\t\t\t<data>
\t\t\tAAEC
\t\t\t</data>
\t\t</dict>
\t</array>
\t<key>utJeTitel</key>
\t<dict>
\t\t<key>film</key>
\t\t<string></string>
\t\t<key>show</key>
\t\t<string>{\"titel\":\"R&amp;B &lt;ü&gt; &#228;&#xE4;\"}</string>
\t</dict>
</dict>
</plist>
";

    #[test]
    fn tables_and_texts_are_read_and_the_rest_is_stepped_over() {
        let all = read(FILE.as_bytes()).unwrap();
        assert_eq!(all.get("flags"), Some(&Node::Other));
        let table = all.get("utJeTitel").unwrap();
        assert_eq!(table.get("film"), Some(&Node::Text(String::new())));
        let show = r#"{"titel":"R&B <ü> ää"}"#;
        assert_eq!(table.get("show"), Some(&Node::Text(show.into())));
        assert_eq!(table.get("other"), None);
        assert_eq!(
            read(b"<plist><dict/></plist>"),
            Some(Node::Table(BTreeMap::new()))
        );
    }

    #[test]
    fn a_file_cut_off_anywhere_is_unreadable() {
        let whole = FILE.trim_end();
        for end in (0..whole.len()).filter(|end| whole.is_char_boundary(*end)) {
            assert_eq!(read(&whole.as_bytes()[..end]), None, "{end}");
        }
    }

    #[test]
    fn what_is_no_such_list_is_unreadable() {
        let deep = format!("<plist>{}", "<array>".repeat(100_000));
        for bad in [
            "",
            "bplist00",
            "{}",
            "<plist><dict><string>a</string></dict></plist>",
            "<plist><dict><key>a</key></dict></plist>",
            "<plist><string>a<b></b></string></plist>",
            "<plist><string>&nothing;</string></plist>",
            "<plist><string>&#xD800;</string></plist>",
            deep.as_str(),
        ] {
            assert_eq!(read(bad.as_bytes()), None);
        }
        assert_eq!(read(b"<plist><string>\xFF</string></plist>"), None);
    }
}
