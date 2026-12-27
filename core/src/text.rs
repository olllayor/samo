//! From recognized words to the text that gets typed: spacing, filler words, spoken line breaks, replacements.
//!
//! These are plain rules, so the same speech always gives the same text and nothing is invented.

use serde::Deserialize;
use tinyasr::Word;

#[derive(Clone, Debug, Deserialize)]
pub struct Replacement {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub remove_fillers: bool,
    pub spoken_line_breaks: bool,
    pub replacements: Vec<Replacement>,
}

/// Words as running text. `join` marks a word written without a space before it (Chinese characters, line breaks).
pub fn join(words: &[Word]) -> String {
    let mut s = String::new();
    for w in words {
        if !w.join && !s.is_empty() && !s.ends_with('\n') {
            s.push(' ');
        }
        s.push_str(&w.text);
    }
    s
}

/// Applies `rules` to `text` spoken in `lang`.
pub fn clean(text: &str, lang: &str, rules: &Rules) -> String {
    let mut s = text.trim().to_string();
    let english = lang.split(['-', '_']).next() == Some("en");
    if rules.remove_fillers && english {
        s = remove_fillers(&s);
    }
    if rules.spoken_line_breaks && english {
        s = line_breaks(&s);
    }
    replace(&s, &rules.replacements).trim().to_string()
}

const FILLERS: &[&str] = &["um", "umm", "uh", "uhh", "uhm", "erm"];

fn ends_sentence(s: &str) -> bool {
    s.trim_end_matches(['"', '\'', ')', '”', '’']).ends_with(['.', '?', '!', '…'])
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Drops "um" and the like with the comma that belongs to them, keeping sentence ends and capitals right.
fn remove_fillers(text: &str) -> String {
    let lines = text.split('\n').map(|line| {
        let mut out: Vec<String> = Vec::new();
        let mut capital = false; // the filler dropped just now opened a sentence
        for token in line.split(' ').filter(|t| !t.is_empty()) {
            let bare = token.trim_matches(|c: char| !c.is_alphanumeric());
            if FILLERS.contains(&bare.to_lowercase().as_str()) {
                capital |= out.last().is_none_or(|p| ends_sentence(p));
                if ends_sentence(token)
                    && let Some(prev) = out.last_mut()
                    && !ends_sentence(prev)
                {
                    // "I agree, um." is "I agree."
                    let mark = token.chars().last().unwrap_or('.');
                    prev.truncate(prev.trim_end_matches([',', ';', ':']).len());
                    prev.push(mark);
                }
                continue;
            }
            out.push(if std::mem::take(&mut capital) { capitalize(token) } else { token.to_string() });
        }
        out.join(" ")
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// "New line" and "new paragraph" become breaks when spoken as a phrase of their own, set off by punctuation on both
/// sides. "We opened a new line of business" stays as it is.
fn line_breaks(text: &str) -> String {
    let tokens: Vec<&str> = text.split(' ').filter(|t| !t.is_empty()).collect();
    let mut out = String::new();
    let mut capital = false;
    let mut i = 0;
    while i < tokens.len() {
        let set_off = out.is_empty() || out.ends_with(['.', ',', '?', '!', ':', ';', '\n']);
        if set_off && i + 1 < tokens.len() && tokens[i].eq_ignore_ascii_case("new") {
            let second = tokens[i + 1];
            let word = second.trim_end_matches(['.', ',', '!', '?', ':', ';']);
            let closed = word.len() < second.len() || i + 2 == tokens.len();
            let brk = match word.to_ascii_lowercase().as_str() {
                "line" => "\n",
                "paragraph" => "\n\n",
                _ => "",
            };
            if closed && !brk.is_empty() {
                out.truncate(out.trim_end_matches([',', ' ']).len());
                out.push_str(brk);
                capital = true;
                i += 2;
                continue;
            }
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push(' ');
        }
        out.push_str(&if std::mem::take(&mut capital) { capitalize(tokens[i]) } else { tokens[i].to_string() });
        i += 1;
    }
    out
}

/// Whole-word, case-insensitive replacements in one pass: the longest match wins and results are not replaced again.
fn replace(text: &str, rules: &[Replacement]) -> String {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let mut rules: Vec<(Vec<char>, &str)> = rules
        .iter()
        .map(|r| (r.from.trim().chars().map(lower).collect::<Vec<_>>(), r.to.as_str()))
        .filter(|(from, _)| !from.is_empty())
        .collect();
    if rules.is_empty() {
        return text.to_string();
    }
    rules.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
    let chars: Vec<char> = text.chars().collect();
    // a boundary is only needed where the phrase itself starts or ends with a letter or digit
    let edge = |a: Option<&char>, b: char| !(b.is_alphanumeric() && a.is_some_and(|c| c.is_alphanumeric()));
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let hit = rules.iter().find(|(from, _)| {
            let end = i + from.len();
            end <= chars.len()
                && chars[i..end].iter().zip(from).all(|(a, b)| lower(*a) == *b)
                && edge(i.checked_sub(1).and_then(|p| chars.get(p)), from[0])
                && edge(chars.get(end), from[from.len() - 1])
        });
        match hit {
            Some((from, to)) => {
                out.push_str(to);
                i += from.len();
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> Word {
        Word { text: text.into(), start: 0.0, end: 0.0, join }
    }

    fn all(text: &str) -> String {
        clean(text, "en", &Rules { remove_fillers: true, spoken_line_breaks: true, replacements: vec![] })
    }

    fn swap(text: &str, pairs: &[(&str, &str)]) -> String {
        let replacements = pairs.iter().map(|(f, t)| Replacement { from: f.to_string(), to: t.to_string() }).collect();
        clean(text, "en", &Rules { replacements, ..Default::default() })
    }

    #[test]
    fn joins_words() {
        assert_eq!(join(&[word("Hello,", false), word("world.", false)]), "Hello, world.");
        assert_eq!(join(&[word("One.", false), word("\n\n", true), word("Two.", false)]), "One.\n\nTwo.");
        assert_eq!(join(&[word("你", false), word("好", true)]), "你好");
    }

    #[test]
    fn drops_fillers() {
        assert_eq!(all("Um, so I think, uh, we should go."), "So I think, we should go.");
        assert_eq!(all("I agree, um."), "I agree.");
        assert_eq!(all("Stop. Uh, wait."), "Stop. Wait.");
        assert_eq!(all("The umbrella hums, uh-huh."), "The umbrella hums, uh-huh.");
        assert_eq!(all("Um."), "");
    }

    #[test]
    fn keeps_um_in_other_languages() {
        let rules = Rules { remove_fillers: true, ..Default::default() };
        assert_eq!(clean("Um carro novo.", "pt", &rules), "Um carro novo.");
    }

    #[test]
    fn breaks_lines_only_on_command() {
        assert_eq!(all("Hi Anna. New line. how are you?"), "Hi Anna.\nHow are you?");
        assert_eq!(all("First point, new paragraph, second point."), "First point\n\nSecond point.");
        assert_eq!(all("We opened a new line of business."), "We opened a new line of business.");
        assert_eq!(all("Yes, new line managers start today."), "Yes, new line managers start today.");
    }

    #[test]
    fn replaces_whole_words_longest_first() {
        assert_eq!(swap("Ask same o about it.", &[("same o", "samo")]), "Ask samo about it.");
        assert_eq!(swap("catalog cat", &[("cat", "dog")]), "catalog dog");
        assert_eq!(swap("my email address", &[("my email", "a@b.c"), ("my email address", "x@y.z")]), "x@y.z");
        assert_eq!(swap("Привет, САМО!", &[("само", "samo")]), "Привет, samo!");
        assert_eq!(swap("a b", &[("a", "b"), ("b", "a")]), "b a");
        assert_eq!(swap("i like c++ a lot", &[("c++", "C++")]), "i like C++ a lot");
    }
}
