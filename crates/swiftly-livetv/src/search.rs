//! LT-19: channel search over names and numbers.

use crate::model::{Channel, ChannelId, Program, UtcMs};

/// Indices into `channels` (hidden ones excluded), best match first, channel order within a rank.
/// Ranks: exact number, number prefix, name prefix, a word's prefix, substring of name or number.
/// An empty query returns every visible channel in order. Case and diacritics are ignored
/// ("Française" is found by "francaise", "Straße" by "strasse").
pub fn search(channels: &[Channel], query: &str) -> Vec<usize> {
    let q = fold(query.trim());
    let mut hits: Vec<(u8, usize)> = channels
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.hidden)
        .filter_map(|(i, c)| rank(c, &q).map(|r| (r, i)))
        .collect();
    hits.sort_by_key(|&(r, i)| (r, i));
    hits.into_iter().map(|(_, i)| i).collect()
}

fn rank(c: &Channel, q: &str) -> Option<u8> {
    if q.is_empty() {
        return Some(0);
    }
    let number = fold(&c.number.text);
    let name = fold(&c.name);
    if number == q {
        Some(0)
    } else if number.starts_with(q) {
        Some(1)
    } else if name.starts_with(q) {
        Some(2)
    } else if name
        .split(|ch: char| !ch.is_alphanumeric())
        .any(|w| w.starts_with(q))
    {
        Some(3)
    } else if name.contains(q) || number.contains(q) {
        Some(4)
    } else {
        None
    }
}

/// Lower case with the common Latin diacritics removed and "ß" spelled "ss".
fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars().flat_map(char::to_lowercase) {
        match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'ď' | 'đ' => out.push('d'),
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => out.push('g'),
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => out.push('i'),
            'ķ' => out.push('k'),
            'ĺ' | 'ļ' | 'ľ' | 'ł' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => out.push('o'),
            'ŕ' | 'ŗ' | 'ř' => out.push('r'),
            'ś' | 'ŝ' | 'ş' | 'š' => out.push('s'),
            'ţ' | 'ť' => out.push('t'),
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            other => out.push(other),
        }
    }
    out
}

/// One channel with the programs the host has loaded for it.
#[derive(Debug, Clone)]
pub struct SearchRow<'a> {
    pub channel: &'a Channel,
    pub programs: Vec<&'a Program>,
}

/// A program that matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramHit {
    pub channel: ChannelId,
    pub program: Program,
}

/// Program matches, split by whether they are on air at the asked time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgramHits {
    /// On air now: best match first, then in row order.
    pub airing: Vec<ProgramHit>,
    /// Starting after now: earliest first, then best match.
    pub later: Vec<ProgramHit>,
}

/// A program's rank for a folded query: title prefix, a word of the title, the title, the episode
/// title. `None` when nothing matches.
fn program_rank(p: &Program, q: &str) -> Option<u8> {
    let title = fold(&p.title);
    if title.starts_with(q) {
        Some(0)
    } else if title
        .split(|ch: char| !ch.is_alphanumeric())
        .any(|w| w.starts_with(q))
    {
        Some(1)
    } else if title.contains(q) {
        Some(2)
    } else if p
        .episode_title
        .as_ref()
        .is_some_and(|e| fold(e).contains(q))
    {
        Some(3)
    } else {
        None
    }
}

/// Searches the titles and episode titles of the loaded programs, case and diacritics ignored like
/// [`search`]. Hidden channels are skipped; programs that ended before `now` are not offered; an
/// empty query finds nothing.
pub fn search_programs(rows: &[SearchRow<'_>], query: &str, now: UtcMs) -> ProgramHits {
    let q = fold(query.trim());
    if q.is_empty() {
        return ProgramHits::default();
    }
    // (rank, row index, start, hit)
    let mut airing: Vec<(u8, usize, UtcMs, ProgramHit)> = Vec::new();
    let mut later: Vec<(u8, usize, UtcMs, ProgramHit)> = Vec::new();
    for (i, row) in rows.iter().enumerate().filter(|(_, r)| !r.channel.hidden) {
        for p in &row.programs {
            let Some(rank) = program_rank(p, &q) else {
                continue;
            };
            let hit = ProgramHit {
                channel: row.channel.id.clone(),
                program: (*p).clone(),
            };
            if p.start <= now && now < p.end {
                airing.push((rank, i, p.start, hit));
            } else if p.start > now {
                later.push((rank, i, p.start, hit));
            }
        }
    }
    airing.sort_by_key(|(rank, i, start, _)| (*rank, *i, *start));
    later.sort_by_key(|(rank, i, start, _)| (*start, *rank, *i));
    ProgramHits {
        airing: airing.into_iter().map(|t| t.3).collect(),
        later: later.into_iter().map(|t| t.3).collect(),
    }
}
