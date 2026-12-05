use std::collections::HashMap;

const USER_WORD_BOOST: u32 = 25_000;
const BIGRAM_BOOST: u32 = 40_000;
const USER_BIGRAM_BOOST: u32 = 60_000;

const DEFAULT_BIGRAMS: &[(&str, &str, u32)] = &[
    ("i", "am", 95_000),
    ("i", "have", 85_000),
    ("i", "will", 80_000),
    ("i", "would", 75_000),
    ("i", "need", 70_000),
    ("thank", "you", 120_000),
    ("thanks", "for", 90_000),
    ("please", "help", 80_000),
    ("please", "send", 75_000),
    ("please", "wait", 70_000),
    ("how", "are", 95_000),
    ("how", "to", 85_000),
    ("how", "do", 80_000),
    ("want", "to", 95_000),
    ("need", "to", 95_000),
    ("going", "to", 95_000),
    ("have", "to", 90_000),
    ("have", "a", 85_000),
    ("in", "the", 95_000),
    ("on", "the", 90_000),
    ("to", "the", 90_000),
    ("to", "be", 88_000),
    ("of", "the", 95_000),
    ("for", "the", 90_000),
    ("for", "you", 85_000),
    ("good", "morning", 80_000),
    ("good", "night", 75_000),
    ("see", "you", 85_000),
    ("let", "me", 85_000),
    ("can", "you", 90_000),
    ("could", "you", 90_000),
    ("would", "you", 88_000),
    ("what", "is", 85_000),
    ("this", "is", 85_000),
    ("it", "is", 90_000),
    ("there", "is", 85_000),
    ("you", "are", 90_000),
    ("we", "are", 85_000),
];

#[derive(Debug, Clone)]
pub struct WordPredictor {
    unigrams: Vec<(String, u32)>,
    unigram_index: HashMap<String, usize>,
    bigrams: HashMap<String, Vec<(String, u32)>>,
    user_words: HashMap<String, u32>,
    user_bigrams: HashMap<(String, String), u32>,
}

impl Default for WordPredictor {
    fn default() -> Self {
        let mut bigrams: HashMap<String, Vec<(String, u32)>> = HashMap::new();
        for &(w1, w2, score) in DEFAULT_BIGRAMS {
            bigrams
                .entry(w1.to_owned())
                .or_default()
                .push((w2.to_owned(), score));
        }
        Self {
            unigrams: Vec::new(),
            unigram_index: HashMap::new(),
            bigrams,
            user_words: HashMap::new(),
            user_bigrams: HashMap::new(),
        }
    }
}

impl WordPredictor {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn from_word_list(contents: &str) -> Self {
        let mut pred = Self::default();
        let mut in_bigrams_section = false;

        for (idx, line) in contents.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('#') {
                if trimmed.to_ascii_lowercase().contains("bigram") {
                    in_bigrams_section = true;
                }
                continue;
            }
            if trimmed.eq_ignore_ascii_case("[bigrams]") {
                in_bigrams_section = true;
                continue;
            }
            if trimmed.eq_ignore_ascii_case("[unigrams]") {
                in_bigrams_section = false;
                continue;
            }

            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }

            if let Some((w1, w2)) = parts[0].split_once('>') {
                let freq = parts
                    .get(1)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(50_000);
                pred.insert_bigram(w1, w2, freq);
                continue;
            }

            if (in_bigrams_section || (parts.len() >= 3 && parts[2].parse::<u32>().is_ok()))
                && parts.len() >= 2
            {
                let freq = parts
                    .get(2)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(50_000);
                pred.insert_bigram(parts[0], parts[1], freq);
                continue;
            }

            let word = parts[0].to_ascii_lowercase();
            let freq = parts
                .get(1)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or_else(|| 100_000u32.saturating_sub(idx as u32));
            if let Some(&existing) = pred.unigram_index.get(&word) {
                if freq > pred.unigrams[existing].1 {
                    pred.unigrams[existing].1 = freq;
                }
            } else {
                let pos = pred.unigrams.len();
                pred.unigram_index.insert(word.clone(), pos);
                pred.unigrams.push((word, freq));
            }
        }

        pred
    }

    fn insert_bigram(&mut self, w1: &str, w2: &str, freq: u32) {
        let a = w1.trim().to_ascii_lowercase();
        let b = w2.trim().to_ascii_lowercase();
        if a.is_empty() || b.is_empty() {
            return;
        }
        let list = self.bigrams.entry(a).or_default();
        if let Some(entry) = list.iter_mut().find(|(w, _)| w == &b) {
            entry.1 = entry.1.max(freq);
        } else {
            list.push((b, freq));
        }
    }

    pub fn learn_word(&mut self, word: &str) {
        let clean = word.trim().to_ascii_lowercase();
        if clean.is_empty() {
            return;
        }
        *self.user_words.entry(clean).or_insert(0) += 1;
    }

    pub fn learn_bigram(&mut self, prev: &str, next: &str) {
        let p = prev.trim().to_ascii_lowercase();
        let n = next.trim().to_ascii_lowercase();
        if p.is_empty() || n.is_empty() {
            return;
        }
        *self.user_bigrams.entry((p, n)).or_insert(0) += 1;
    }

    pub fn record_committed_word(&mut self, prev_word: Option<&str>, word: &str) {
        self.learn_word(word);
        if let Some(prev) = prev_word {
            self.learn_bigram(prev, word);
        }
    }

    #[must_use]
    pub fn suggest(&self, prefix: &str, prev_word: Option<&str>) -> Vec<String> {
        let p = prefix.trim().to_ascii_lowercase();
        let prev_clean = prev_word
            .map(|w| w.trim().to_ascii_lowercase())
            .filter(|w| !w.is_empty());

        let mut scores: HashMap<String, u32> = HashMap::new();

        for (word, freq) in &self.unigrams {
            if p.is_empty() || word.starts_with(&p) {
                let user_boost = self
                    .user_words
                    .get(word)
                    .copied()
                    .unwrap_or(0)
                    .saturating_mul(USER_WORD_BOOST);
                scores.insert(word.clone(), freq.saturating_add(user_boost));
            }
        }

        for (word, &count) in &self.user_words {
            if p.is_empty() || word.starts_with(&p) {
                let entry = scores.entry(word.clone()).or_insert(0);
                *entry = (*entry).max(count.saturating_mul(USER_WORD_BOOST));
            }
        }

        if let Some(ref prev) = prev_clean {
            if let Some(followers) = self.bigrams.get(prev) {
                for (word, freq) in followers {
                    if p.is_empty() || word.starts_with(&p) {
                        let entry = scores.entry(word.clone()).or_insert(0);
                        *entry = entry.saturating_add(BIGRAM_BOOST.saturating_add(*freq));
                    }
                }
            }
            for ((u_prev, u_next), &count) in &self.user_bigrams {
                if u_prev == prev && (p.is_empty() || u_next.starts_with(&p)) {
                    let entry = scores.entry(u_next.clone()).or_insert(0);
                    *entry = entry.saturating_add(count.saturating_mul(USER_BIGRAM_BOOST));
                }
            }
        }

        let mut ranked: Vec<(String, u32)> = scores.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.into_iter().take(5).map(|(w, _)| w).collect()
    }
}
