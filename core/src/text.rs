//! From recognized words to the text that gets typed: spacing, filler words, spoken commands, replacements, and how
//! the text joins what is already around the cursor.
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
    /// Leave out "um" and words said twice by accident.
    pub remove_fillers: bool,
    /// "New line", "new paragraph", "scratch that".
    pub spoken_commands: bool,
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
        s = remove_repeats(&remove_fillers(&s));
    }
    if rules.spoken_commands && english {
        s = commands(&s);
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

/// Words that are only ever doubled by accident. Others can be right, so they are not here: "had had", "I told you you
/// could", "what it is is", "when I saw it it was gone".
const STUTTERS: &[&str] = &[
    "i", "the", "a", "an", "to", "and", "of", "we", "he", "she", "they", "my", "but", "for", "with", "i'm", "it's", "we're",
];

/// "I I think the the plan" is "I think the plan".
fn remove_repeats(text: &str) -> String {
    let lines = text.split('\n').map(|line| {
        let mut out: Vec<&str> = Vec::new();
        for token in line.split(' ').filter(|t| !t.is_empty()) {
            if let Some(prev) = out.last() {
                // a comma between them is part of the stumble ("the, the plan"), a full stop is not
                let said = prev.trim_end_matches(',');
                let bare = token.trim_end_matches(|c: char| c.is_ascii_punctuation());
                if said.eq_ignore_ascii_case(bare) && STUTTERS.contains(&said.to_lowercase().as_str()) {
                    if bare.len() < token.len() {
                        out.pop();
                        out.push(token);
                    } else {
                        let n = out.len() - 1;
                        out[n] = said;
                    }
                    continue;
                }
            }
            out.push(token);
        }
        out.join(" ")
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Spoken commands: "new line", "new paragraph", and "scratch that", which takes back the sentence before it.
///
/// They count only as a phrase of their own, set off by punctuation on both sides. "We opened a new line of business"
/// stays as it is.
fn commands(text: &str) -> String {
    let tokens: Vec<&str> = text.split(' ').filter(|t| !t.is_empty()).collect();
    let mut out = String::new();
    let mut capital = false;
    let mut i = 0;
    while i < tokens.len() {
        let set_off = out.is_empty() || out.ends_with(['.', ',', '?', '!', ':', ';', '\n', '…']);
        if set_off && i + 1 < tokens.len() {
            let second = tokens[i + 1];
            let word = second.trim_end_matches(['.', ',', '!', '?', ':', ';', '…']);
            let closed = word.len() < second.len() || i + 2 == tokens.len();
            let phrase = format!("{} {}", tokens[i], word).to_ascii_lowercase();
            let known = closed && match phrase.as_str() {
                "new line" | "new paragraph" => {
                    out.truncate(out.trim_end_matches([',', ' ']).len());
                    out.push_str(if phrase == "new line" { "\n" } else { "\n\n" });
                    true
                }
                "scratch that" => {
                    let said = out.trim_end_matches(|c: char| c.is_whitespace() || c.is_ascii_punctuation() || c == '…');
                    let keep = said.rfind(['.', '?', '!', '…', '\n']).map_or(0, |at| {
                        at + said[at..].chars().next().map_or(0, char::len_utf8)
                    });
                    out.truncate(keep);
                    true
                }
                _ => false,
            };
            if known {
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

/// First words that are written in lowercase anywhere but at the start of a sentence. Names are not here, because
/// nothing tells "Will" from "will".
#[rustfmt::skip]
const LOWERCASE: &[&str] = &[
    "a", "about", "after", "all", "also", "an", "and", "any", "are", "as", "at", "because", "before", "but", "by", "can",
    "could", "did", "do", "does", "each", "every", "for", "from", "had", "has", "have", "he", "her", "his", "how", "if",
    "in", "into", "is", "it", "it's", "its", "just", "like", "maybe", "more", "most", "my", "no", "not", "now", "of", "on",
    "or", "our", "over", "please", "she", "should", "since", "so", "some", "that", "that's", "the", "their", "then",
    "there", "these", "they", "this", "those", "to", "until", "was", "we", "we're", "were", "what", "when", "where",
    "which", "while", "who", "why", "with", "without", "would", "yes", "you", "your",
];

/// Joins a dictation to the text around the cursor: a space after a word, no capital in the middle of a sentence, no
/// full stop in front of the rest of one. `before` and `after` are what is there, as much as the host knows.
pub fn fit(text: &str, before: &str, after: &str, lang: &str) -> String {
    let mut s = text.to_string();
    let spaced = !["zh", "yue", "ja", "th", "lo", "km", "my"].contains(&lang.split(['-', '_']).next().unwrap_or(""));
    // the end of a sentence in the middle of another
    let rest = after.trim_start_matches([' ', '\u{a0}']);
    if rest.chars().next().is_some_and(char::is_lowercase) && s.ends_with('.') && !s.ends_with("..") {
        s.pop();
    }
    let last = before.chars().next_back();
    let open = before.trim_end_matches([' ', '\u{a0}']).chars().next_back();
    let inside = open.is_some_and(|c| c.is_alphanumeric() || ",;(".contains(c));
    if inside && lang.split(['-', '_']).next() == Some("en") {
        let first = s.split(|c: char| !(c.is_alphanumeric() || c == '\'')).next().unwrap_or("").to_string();
        let lower = first.to_lowercase();
        if LOWERCASE.contains(&lower.as_str()) {
            s.replace_range(..first.len(), &lower);
        }
    }
    if spaced && last.is_some_and(|c| c.is_alphanumeric() || ".,!?:;…)]”\"%".contains(c)) && !s.starts_with(['\n', ',', '.']) {
        s.insert(0, ' ');
    }
    if spaced && after.starts_with(char::is_alphanumeric) && !s.ends_with('\n') {
        s.push(' ');
    }
    s
}

/// Whether a language model that was asked to polish `said` stuck to it. It may drop and repair words. When it answers,
/// explains, adds or leaves out a good part, its text is not used.
pub fn faithful(said: &str, polished: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
    };
    let (a, b) = (words(said), words(polished));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let shared = |x: &[String], y: &[String]| x.iter().filter(|w| y.contains(w)).count() as f32 / x.len() as f32;
    // digits are where a small slip does the most harm: every number written has to have been said
    let digits = |w: &&String| w.chars().any(|c| c.is_ascii_digit());
    let spelled = a.iter().any(|w| digits(&w));
    let invented = spelled && b.iter().filter(digits).any(|w| !a.contains(w));
    let negations = |x: &[String]| x.iter().filter(|w| *w == "not" || *w == "no" || *w == "never" || w.ends_with("n't") || w.ends_with("n’t")).count();
    // new words: a grammar fix changes short words and endings, an answer brings in new ones
    let stem = |w: &str| w.chars().take(4).collect::<String>();
    let new = b.iter().filter(|w| {
        w.chars().count() > 3 && !LOWERCASE.contains(&w.as_str()) && !digits(w) && !a.iter().any(|o| stem(o) == stem(w))
    });
    let new = new.count();
    !invented && new <= b.len() / 12 && shared(&b, &a) >= 0.7 && shared(&a, &b) >= 0.6 && b.len() <= a.len() + 3 && negations(&a) == negations(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> Word {
        Word { text: text.into(), start: 0.0, end: 0.0, join }
    }

    fn all(text: &str) -> String {
        clean(text, "en", &Rules { remove_fillers: true, spoken_commands: true, replacements: vec![] })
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

    #[test]
    fn drops_words_said_twice() {
        assert_eq!(all("I I think the, the plan is fine."), "I think the plan is fine.");
        assert_eq!(all("He had had enough, and that that was it."), "He had had enough, and that that was it.");
        assert_eq!(all("I told you you could. What it is is unclear."), "I told you you could. What it is is unclear.");
        assert_eq!(all("Give it to me. Me too."), "Give it to me. Me too.");
        assert_eq!(all("What is it? It is late."), "What is it? It is late.");
    }

    #[test]
    fn takes_back_the_last_sentence() {
        assert_eq!(all("Hi Bob. See you Monday. Scratch that. see you Tuesday."), "Hi Bob. See you Tuesday.");
        assert_eq!(all("Send it to Bob, scratch that, send it to Ann."), "Send it to Ann.");
        assert_eq!(all("Forget it. Scratch that."), "");
        assert_eq!(all("We had to scratch that idea."), "We had to scratch that idea.");
    }

    #[test]
    fn fits_the_text_around_the_cursor() {
        assert_eq!(fit("The end.", "", "", "en"), "The end.");
        assert_eq!(fit("The end.", "Hello.", "", "en"), " The end.");
        assert_eq!(fit("The end.", "This is ", "", "en"), "the end.");
        assert_eq!(fit("The big", "I saw", "dog", "en"), " the big ");
        assert_eq!(fit("Very big.", "a ", " dog", "en"), "Very big");
        assert_eq!(fit("London is far.", "I think ", "", "en"), "London is far.");
        assert_eq!(fit("Hello.", "Dear Ann,\n", "", "en"), "Hello.");
        assert_eq!(fit("你好。", "我说", "", "zh-Hans"), "你好。");
        assert_eq!(fit("Привет.", "Да.", "", "ru"), " Привет.");
        assert_eq!(fit("Wait...", "", " and", "en"), "Wait...");
    }

    #[test]
    fn notices_a_polish_that_strays() {
        let said = "so basically i think we should not ship it on friday because the the tests they fail";
        assert!(faithful(said, "I think we should not ship it on Friday because the tests fail."));
        assert!(!faithful(said, "I think we should ship it on Friday because the tests fail."));
        assert!(!faithful(said, "Sure! Here is the polished text: we should not ship it on Friday."));
        assert!(!faithful("what is the capital of france", "The capital of France is Paris."));
        assert!(!faithful("pay 50 dollars to ann", "Pay 500 dollars to Ann."));
        assert!(!faithful(said, ""));
    }
}
