//! `Emoji`: a QML singleton for the emoji panel. The system's own panel opens where there is one
//! (`platform`); else the built-in one (`EmojiPanel.qml`) shows the emoji of `data/emoji`.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Emoji = super::EmojiRust;

        /// The groups in keyboard order, as JSON `[{ name, emoji: [[emoji, name], …] }]`.
        #[qinvokable]
        fn groups(self: &Emoji) -> QString;
        /// The emoji whose name or search words have every word of `query`, those with it in the
        /// name first, as JSON `[[emoji, name], …]`.
        #[qinvokable]
        fn find(self: &Emoji, query: &QString) -> QString;
        /// Opens the system's own panel; `builtInWanted` follows when it has none.
        #[qinvokable]
        #[cxx_name = "openPanel"]
        fn open_panel(self: Pin<&mut Emoji>);
        /// A composer's emoji button: the active window's panel opens for its focused text.
        #[qsignal]
        #[cxx_name = "panelAsked"]
        fn panel_asked(self: Pin<&mut Emoji>);
        #[qsignal]
        #[cxx_name = "builtInWanted"]
        fn built_in_wanted(self: Pin<&mut Emoji>);
    }

    impl cxx_qt::Threading for Emoji {}
}

use std::pin::Pin;

use cxx_qt::Threading;
use cxx_qt_lib::QString;

/// Written by `tools/emoji_data.py`: `#` and a name starts a group, then a line per emoji.
const DATA: &str = include_str!("../data/emoji/emoji.tsv");

#[derive(Default)]
pub struct EmojiRust;

struct Entry {
    emoji: &'static str,
    name: &'static str,
    words: &'static str,
}

/// The entry of a line; a group's line has no tab (the emoji `#️⃣` starts with `#` too).
fn entry(line: &'static str) -> Option<Entry> {
    let mut parts = line.split('\t');
    Some(Entry {
        emoji: parts.next()?,
        name: parts.next()?,
        words: parts.next().unwrap_or_default(),
    })
}

fn groups() -> serde_json::Value {
    let mut groups: Vec<(&str, Vec<[&str; 2]>)> = Vec::new();
    for line in DATA.lines() {
        match (entry(line), groups.last_mut()) {
            (Some(e), Some((_, emoji))) => emoji.push([e.emoji, e.name]),
            _ => groups.push((line.trim_start_matches('#'), Vec::new())),
        }
    }
    groups
        .into_iter()
        .map(|(name, emoji)| serde_json::json!({ "name": name, "emoji": emoji }))
        .collect()
}

fn find(query: &str) -> Vec<[&'static str; 2]> {
    let query = query.to_lowercase();
    let wanted: Vec<&str> = query.split_whitespace().collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let has = |text: &str, start: &str| {
        text.split([' ', ':', '-', ','])
            .any(|word| word.to_lowercase().starts_with(start))
    };
    let mut found: Vec<(bool, Entry)> = DATA
        .lines()
        .filter_map(entry)
        .filter(|e| wanted.iter().all(|w| has(e.name, w) || has(e.words, w)))
        .map(|e| (!wanted.iter().all(|w| has(e.name, w)), e))
        .collect();
    found.sort_by_key(|(by_words, _)| *by_words);
    found.into_iter().map(|(_, e)| [e.emoji, e.name]).collect()
}

impl qobject::Emoji {
    fn groups(&self) -> QString {
        QString::from(groups().to_string().as_str())
    }

    fn find(&self, query: &QString) -> QString {
        let found = serde_json::json!(find(&query.to_string()));
        QString::from(found.to_string().as_str())
    }

    fn open_panel(self: Pin<&mut Self>) {
        let platform = crate::platform::current();
        if platform.show_emoji_panel() {
            return;
        }
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            if !platform.run_emoji_app() {
                let _ = qt.queue(|emoji| emoji.built_in_wanted());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_a_group_or_an_emoji() {
        let groups = groups();
        let groups = groups.as_array().unwrap();
        assert_eq!(groups.len(), 9);
        let count: usize = groups
            .iter()
            .map(|g| g["emoji"].as_array().unwrap().len())
            .sum();
        assert_eq!(count + groups.len(), DATA.lines().count());
        assert!(
            groups
                .iter()
                .all(|g| !g["name"].as_str().unwrap().is_empty())
        );
        assert_eq!(find("keycap #").first().unwrap()[0], "#️⃣");
    }

    #[test]
    fn a_search_finds_names_first_then_other_words() {
        let names = |query| -> Vec<&str> { find(query).into_iter().map(|e| e[1]).collect() };
        assert_eq!(names("thumbs up"), ["thumbs up"]);
        assert_eq!(names("  THUMBS   u"), ["thumbs up"]);
        assert_eq!(names("tada"), ["party popper"], "a search word");
        let heart = names("heart");
        let last_named = heart.iter().rposition(|n| n.contains("heart")).unwrap();
        assert!(heart[..last_named].iter().all(|n| n.contains("heart")));
        assert!(heart.len() > last_named + 1, "and those that only mean it");
        assert!(names("").is_empty() && names("\t").is_empty() && names("zzzz").is_empty());
    }
}
