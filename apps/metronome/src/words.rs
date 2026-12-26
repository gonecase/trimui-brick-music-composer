//! Words that a voice can say, and which one belongs to a place in a beat.

use crate::sounds::Sound;

/// All words, in the order of the recordings; a word is known by its place here, from 1.
pub const WORDS: [&str; 32] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen",
    "fifteen", "sixteen", "e", "and", "a", "trip", "let", // counting
    "tha", "ka", "ki", "ta", "dhi", "mi", "gi", "na", "thom", "jho", "nu", // konnakol
];

pub fn word(name: &str) -> u8 {
    WORDS.iter().position(|w| *w == name).map_or(0, |i| i as u8 + 1)
}

pub fn name(word: u8) -> &'static str {
    (word as usize).checked_sub(1).and_then(|i| WORDS.get(i)).copied().unwrap_or("")
}

/// Counting: "1 e & a", "1 trip let", "1 &". `beat` from 0, part `k` of `div`.
pub fn count(beat: usize, k: usize, div: usize) -> u8 {
    if k == 0 {
        return (beat % 16) as u8 + 1;
    }
    word(match (div, k) {
        (2, _) => "and",
        (3, 1) => "trip",
        (3, _) => "let",
        (4, 1) => "e",
        (4, 2) => "and",
        (4, _) => "a",
        (6, 1 | 4) => "trip",
        (6, 2 | 5) => "let",
        (6, _) => "and",
        // no usual words for these
        _ => return ((k % 16) + 1) as u8,
    })
}

/// Konnakol for `div` parts of a beat.
pub fn konnakol(k: usize, div: usize) -> u8 {
    let said: &[&str] = match div {
        1 => &["tha"],
        2 => &["tha", "ka"],
        3 => &["tha", "ki", "ta"],
        4 => &["tha", "ka", "dhi", "mi"],
        5 => &["tha", "dhi", "gi", "na", "thom"],
        6 => &["tha", "ka", "tha", "ka", "dhi", "mi"],
        7 => &["tha", "ki", "ta", "tha", "ka", "dhi", "mi"],
        8 => &["tha", "ka", "dhi", "mi", "tha", "ka", "jho", "nu"],
        _ => &["tha", "ka", "dhi", "mi", "tha", "dhi", "gi", "na", "thom"],
    };
    word(said[k % said.len()])
}

/// The word for a place in a beat, 0 if the sound does not speak.
pub fn said(sound: Sound, beat: usize, k: usize, div: usize) -> u8 {
    match sound {
        Sound::Count => count(beat, k, div),
        Sound::Konnakol => konnakol(k, div),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_words_exist() {
        let say = |f: &dyn Fn(usize) -> u8, n: usize| (0..n).map(|k| name(f(k))).collect::<Vec<_>>().join(" ");
        assert_eq!(say(&|k| count(2, k, 4), 4), "three e and a");
        assert_eq!(say(&|k| count(0, k, 3), 3), "one trip let");
        assert_eq!(say(&|k| konnakol(k, 5), 5), "tha dhi gi na thom");
        for div in 1..=9 {
            for k in 0..div {
                assert!(count(k, k, div) > 0 && konnakol(k, div) > 0);
            }
        }
    }
}
