//! Random song titles that might spark an idea: "Amber Harbour", "Lanterns at Dusk",
//! "Salt and Thunder". In the spirit of randomname (themed word lists combined in
//! patterns). The lists are plain text in `src/words/`, built into the binary: edit them
//! freely (letters only, one or more words per line, `#` starts a comment line).

use std::sync::OnceLock;

struct Lists {
    adjectives: Vec<&'static str>,
    nouns: Vec<&'static str>,
    places: Vec<&'static str>,
    times: Vec<&'static str>,
    seasons: Vec<&'static str>,
    /// Nouns that read badly as plurals.
    uncountable: Vec<&'static str>,
}

fn words(text: &'static str) -> Vec<&'static str> {
    text.lines().filter(|l| !l.trim_start().starts_with('#')).flat_map(str::split_whitespace).collect()
}

fn lists() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| Lists {
        adjectives: words(include_str!("words/adjectives.txt")),
        nouns: words(include_str!("words/nouns.txt")),
        places: words(include_str!("words/places.txt")),
        times: words(include_str!("words/times.txt")),
        seasons: words(include_str!("words/seasons.txt")),
        uncountable: words(include_str!("words/uncountable.txt")),
    })
}

const PLACE_PREPOSITIONS: &[&str] = &["by", "under", "over", "beyond", "across", "in", "at", "above", "below", "behind"];

#[cfg(test)]
const PREPOSITIONS: &[&str] =
    &["by", "under", "over", "beyond", "across", "in", "at", "above", "below", "behind", "after", "before", "until"];

/// Small fast generator (xorshift64*); good enough for picking words.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }

    /// Seeded from the clock.
    pub fn from_time() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Rng::new(nanos ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number below `n` (n > 0).
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    fn pick(&mut self, list: &[&'static str]) -> &'static str {
        list[(self.next() % list.len() as u64) as usize]
    }
}

fn plural(noun: &str) -> String {
    if noun.ends_with('s') || noun.ends_with('x') || noun.ends_with("sh") || noun.ends_with("ch") {
        format!("{noun}es")
    } else if noun.ends_with('y') && !noun.ends_with("ey") && !noun.ends_with("ay") {
        format!("{}ies", &noun[..noun.len() - 1])
    } else {
        format!("{noun}s")
    }
}

/// One random title: mostly "Adjective Noun"; also "Lanterns at Dusk", "Kites in Winter",
/// "Sparrows over the Harbour", "Salt and Thunder" and "The Adjective Noun".
pub fn random_title(rng: &mut Rng) -> String {
    let l = lists();
    let noun = |rng: &mut Rng| rng.pick(&l.nouns);
    // a countable noun in the plural, for "Lanterns at Dusk"
    let things = |rng: &mut Rng| {
        let n = (0..20).map(|_| rng.pick(&l.nouns)).find(|n| !l.uncountable.contains(n)).unwrap_or("Lantern");
        plural(n)
    };
    match rng.next() % 20 {
        0..=10 => {
            let (a, n) = (rng.pick(&l.adjectives), noun(rng));
            if a == n { format!("{a} Song") } else { format!("{a} {n}") }
        }
        11 => format!("{} {} {}", things(rng), rng.pick(&["at", "after", "before", "until"]), rng.pick(&l.times)),
        12 => format!("{} {} {}", things(rng), rng.pick(&["in", "after", "before", "until"]), rng.pick(&l.seasons)),
        13 | 14 => format!("{} {} the {}", things(rng), rng.pick(PLACE_PREPOSITIONS), rng.pick(&l.places)),
        15 | 16 => {
            let (a, b) = (noun(rng), noun(rng));
            if a == b { format!("{a} and {}", rng.pick(&l.places)) } else { format!("{a} and {b}") }
        }
        _ => format!("The {} {}", rng.pick(&l.adjectives), noun(rng)),
    }
}

/// A random title no existing song uses (and that fits the title editor's limit).
pub fn unique_title(rng: &mut Rng, taken: &[&str], max_len: usize) -> String {
    for _ in 0..200 {
        let t = random_title(rng);
        if t.len() <= max_len && !taken.contains(&t.as_str()) {
            return t;
        }
    }
    // practically unreachable: fall back to a numbered title
    (1..).map(|n| format!("Song {n}")).find(|t| !taken.contains(&t.as_str())).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_varied_unique_and_editable() {
        let mut rng = Rng::new(42);
        let mut seen = Vec::new();
        for _ in 0..300 {
            let taken: Vec<&str> = seen.iter().map(String::as_str).collect();
            let t = unique_title(&mut rng, &taken, 28);
            assert!(t.len() <= 28, "{t}");
            assert!(t.chars().all(|c| c.is_ascii_alphabetic() || c == ' '), "{t}");
            assert!(!seen.contains(&t), "duplicate {t}");
            seen.push(t);
        }
        assert!(seen.iter().any(|t| t.contains(" and ")));
        // all patterns show up
        assert!(seen.iter().any(|t| t.starts_with("The ")));
        assert!(seen.iter().any(|t| PREPOSITIONS.iter().any(|p| t.contains(&format!(" {p} ")))));
    }

    #[test]
    fn word_lists_are_clean() {
        let l = lists();
        assert!(l.adjectives.len() > 400 && l.nouns.len() > 600, "{} {}", l.adjectives.len(), l.nouns.len());
        for w in l.uncountable.iter() {
            assert!(l.nouns.contains(w), "{w} is not in nouns.txt");
        }
        for w in [&l.adjectives, &l.nouns, &l.places, &l.times, &l.seasons].into_iter().flatten() {
            assert!(w.chars().all(|c| c.is_ascii_alphabetic()), "{w}");
        }
    }

    #[test]
    fn plurals() {
        assert_eq!(plural("Lantern"), "Lanterns");
        assert_eq!(plural("Memory"), "Memories");
        assert_eq!(plural("Compass"), "Compasses");
        assert_eq!(plural("Key"), "Keys");
    }
}

#[cfg(test)]
mod sample {
    /// `cargo test -p satb sample_titles -- --ignored --nocapture` prints a fresh batch.
    #[test]
    #[ignore]
    fn sample_titles() {
        let mut rng = super::Rng::from_time();
        for _ in 0..24 {
            println!("{}", super::random_title(&mut rng));
        }
    }
}
