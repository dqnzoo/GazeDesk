use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct WordPredictor {
    unigrams: Vec<(String, u32)>,
    user_words: HashMap<String, u32>,
}

impl WordPredictor {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn from_word_list(contents: &str) -> Self {
        let mut unigrams = Vec::new();
        for (idx, line) in contents.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            if let Some(word) = parts.next() {
                let freq = parts
                    .next()
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or_else(|| 100_000u32.saturating_sub(idx as u32));
                unigrams.push((word.to_ascii_lowercase(), freq));
            }
        }
        Self {
            unigrams,
            user_words: HashMap::new(),
        }
    }

    pub fn learn_word(&mut self, word: &str) {
        let clean = word.trim().to_ascii_lowercase();
        if clean.is_empty() {
            return;
        }
        *self.user_words.entry(clean).or_insert(0) += 1;
    }

    #[must_use]
    pub fn suggest(&self, prefix: &str, _prev_word: Option<&str>) -> Vec<String> {
        let p = prefix.trim().to_ascii_lowercase();
        let mut scored: Vec<(String, u32)> = Vec::new();
        for (word, freq) in &self.unigrams {
            if p.is_empty() || word.starts_with(&p) {
                let user_boost = self.user_words.get(word).copied().unwrap_or(0) * 1000;
                scored.push((word.clone(), freq.saturating_add(user_boost)));
            }
        }
        for (word, count) in &self.user_words {
            if (p.is_empty() || word.starts_with(&p)) && !scored.iter().any(|(w, _)| w == word) {
                scored.push((word.clone(), count * 1000));
            }
        }
        scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        scored.into_iter().take(5).map(|(w, _)| w).collect()
    }
}
