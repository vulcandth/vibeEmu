//! Suggestions only. The address parser never resolves an abbreviation.
use super::{DebuggerState, Symbol, VISIBLE_ROWS};
use crate::ui::debugger::RgbdsSymbols;
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    sync::{Arc, Weak},
};

/// Keep the current search with its field. A different .sym file (including
/// a reload of the same ROM) always has a new name index.
#[derive(Clone, Default)]
pub(super) struct Matches {
    source: Option<Weak<[Symbol]>>,
    query: String,
    rows: Vec<Symbol>,
}

impl Matches {
    pub(super) fn rows<'a>(&'a mut self, debugger: &'a DebuggerState, input: &str) -> &'a [Symbol] {
        let Some(table) = debugger.symbols() else {
            return &[];
        };
        self.find(table, input.trim())
    }

    fn find<'a>(&'a mut self, table: &'a RgbdsSymbols, query: &str) -> &'a [Symbol] {
        let prefix = table.suggestions(query);
        // A full popup of direct hits needs only the binary search. Keep
        // the entire prefix slice available to scrolling and keyboard input.
        if prefix.len() >= VISIBLE_ROWS
            || query.len() < 2
            || !query.is_ascii()
            || !query.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '_' | '.'))
            || query.contains([':', '$'])
        {
            return prefix;
        }
        let source = Arc::downgrade(&table.by_name);
        if self.query == query && self.source.as_ref().is_some_and(|old| old.ptr_eq(&source)) {
            return &self.rows;
        }
        self.source = Some(source);
        query.clone_into(&mut self.query);
        self.rows.clear();
        self.rows.extend_from_slice(prefix);

        let needle: Vec<_> = query.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
        let mut best = BinaryHeap::new();
        for (i, symbol) in table.by_name.iter().enumerate() {
            if symbol
                .name
                .get(..query.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(query))
            {
                continue;
            }
            if let Some(score) = relevance(&symbol.name, &needle) {
                // Keep the best 24, using the original name order to break ties.
                let candidate = (Reverse(score), i);
                if best.len() < 24 {
                    best.push(candidate);
                } else if let Some(mut worst) = best.peek_mut()
                    && candidate < *worst
                {
                    *worst = candidate;
                }
            }
        }
        self.rows.extend(
            best.into_sorted_vec()
                .into_iter()
                .map(|(_, i)| table.by_name[i].clone()),
        );
        &self.rows
    }
}

// Reward initials (CopyBytes, copy_bytes, Map.draw), adjacent letters,
// and short gaps. No allocation per symbol or recursion on long labels.
fn relevance(name: &str, needle: &[u8]) -> Option<i64> {
    let bytes = name.as_bytes();
    let mut next = 0;
    let mut score = -(bytes.len() as i64);
    for &letter in needle {
        let gap = bytes[next..]
            .iter()
            .position(|b| b.eq_ignore_ascii_case(&letter))?;
        let pos = next + gap;
        let word = pos == 0
            || !bytes[pos - 1].is_ascii_alphanumeric()
            || (bytes[pos].is_ascii_uppercase()
                && (bytes[pos - 1].is_ascii_lowercase()
                    || bytes.get(pos + 1).is_some_and(u8::is_ascii_lowercase)));
        if word {
            score += 32;
        }
        if gap == 0 {
            score += 12;
        }
        score -= gap.min(12) as i64;
        next = pos + 1;
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_precede_ranked_initials_and_reload_invalidates_cached_addresses() {
        let table = RgbdsSymbols::parse(concat!(
            "00:0201 cobalt\n00:0202 CopyBytes\n00:0203 copy_bytes\n",
            "01:4242 CBFlag\n01:4243 ScrollLayer.done\n00:0010 ABC\n",
        ))
        .unwrap();
        let mut matches = Matches::default();
        let rows = matches.find(&table, "cB");
        assert_eq!(
            rows.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["CBFlag", "CopyBytes", "copy_bytes", "cobalt"]
        );
        assert_eq!(matches.find(&table, "sld")[0].name, "ScrollLayer.done");
        assert_eq!(matches.find(&table, "copy by")[0].name, "CopyBytes");
        for query in ["", "d", "$cb", "00:cb", "0xcb", "0243", "pcy"] {
            assert!(matches.find(&table, query).is_empty(), "{query}");
        }
        assert_eq!(matches.find(&table, "cpyb")[0].addr, 0x202);
        let reloaded = RgbdsSymbols::parse("00:0300 CopyBytes\n").unwrap();
        assert_eq!(matches.find(&reloaded, "cpyb")[0].addr, 0x300);
        assert!(reloaded.lookup_name("cpyb").is_none());
    }

    #[test]
    fn fuzzy_results_are_bounded_and_stable() {
        let text = (0..100)
            .map(|i| format!("00:{i:04x} LoadTiles{i:02}\n"))
            .collect::<String>();
        let table = RgbdsSymbols::parse(&text).unwrap();
        let mut matches = Matches::default();
        let rows = matches.find(&table, "lt");
        assert_eq!(rows.len(), 24);
        assert_eq!(rows[0].name, "LoadTiles00");
        assert_eq!(rows[23].name, "LoadTiles23");
        assert_eq!(matches.find(&table, "Lo").len(), 100);
    }
}
