const SOFT_HYPHEN: char = '\u{ad}';

pub fn syllable_breaks(word: &str) -> Vec<usize> {
    let lower = word.to_ascii_lowercase();
    let b = lower.as_bytes();
    let mut units: Vec<(usize, bool)> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let two = &b[i..(i + 2).min(b.len())];
        let vowel = is_vowel(b[i]);
        let len = if vowel {
            match two {
                b"ai" | b"au" | b"oi" | b"ei" => 2,
                _ => 1,
            }
        } else {
            match two {
                b"ng" | b"ny" | b"kh" | b"sy" => 2,
                _ => 1,
            }
        };
        units.push((i, vowel));
        i += len;
    }
    let vowels: Vec<usize> = (0..units.len()).filter(|&k| units[k].1).collect();
    let mut breaks = Vec::new();
    for pair in vowels.windows(2) {
        let (a, z) = (pair[0], pair[1]);
        let consonants = z - a - 1;
        let at = match consonants {
            0 => units[z].0,
            1 => units[a + 1].0,
            _ => units[a + 2].0,
        };
        breaks.push(at);
    }
    breaks
}

pub fn syllables(word: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    for at in syllable_breaks(word) {
        out.push(&word[from..at]);
        from = at;
    }
    out.push(&word[from..]);
    out
}

pub fn hyphenation_breaks(word: &str) -> Vec<usize> {
    if !word.bytes().all(|c| c.is_ascii_alphabetic()) {
        return Vec::new();
    }
    syllable_breaks(word)
        .into_iter()
        .filter(|&at| at >= 2 && word.len() - at >= 3)
        .collect()
}

pub fn soft_hyphenate(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let breaks = hyphenation_breaks(word);
        let mut from = 0;
        for at in breaks {
            out.push_str(&word[from..at]);
            out.push(SOFT_HYPHEN);
            from = at;
        }
        out.push_str(&word[from..]);
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

fn is_vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u')
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &[(&str, &str, &str)] = &[
        ("pertanyaan", "per-ta-nya-an", "per-ta-nyaan"),
        ("memperhatikan", "mem-per-ha-ti-kan", "mem-per-ha-ti-kan"),
        ("masyarakat", "ma-sya-ra-kat", "ma-sya-ra-kat"),
        ("instrumen", "in-stru-men", "in-stru-men"),
        ("menyanyi", "me-nya-nyi", "me-nya-nyi"),
        ("santai", "san-tai", "san-tai"),
        ("maaf", "ma-af", "maaf"),
        ("akhir", "a-khir", "akhir"),
        ("bangun", "ba-ngun", "ba-ngun"),
        ("mengambil", "me-ngam-bil", "me-ngam-bil"),
        ("tingkat", "ting-kat", "ting-kat"),
        ("mengganti", "meng-gan-ti", "meng-ganti"),
        ("perempuan", "pe-rem-pu-an", "pe-rem-puan"),
        ("keadaan", "ke-a-da-an", "ke-a-daan"),
        ("pulau", "pu-lau", "pu-lau"),
        ("sekolah", "se-ko-lah", "se-ko-lah"),
        ("syarat", "sya-rat", "sya-rat"),
        ("khusus", "khu-sus", "khu-sus"),
        ("kemerdekaan", "ke-mer-de-ka-an", "ke-mer-de-kaan"),
        ("pelajaran", "pe-la-ja-ran", "pe-la-ja-ran"),
        ("survei", "sur-vei", "sur-vei"),
        ("amboi", "am-boi", "am-boi"),
        ("Jakarta", "Ja-kar-ta", "Ja-karta"),
        ("anak", "a-nak", "anak"),
    ];

    fn joined(word: &str, breaks: &[usize]) -> String {
        let mut s = String::new();
        let mut from = 0;
        for &at in breaks {
            s.push_str(&word[from..at]);
            s.push('-');
            from = at;
        }
        s.push_str(&word[from..]);
        s
    }

    #[test]
    fn kbbi_table() {
        assert!(TABLE.len() >= 20);
        for (word, syl, text) in TABLE {
            assert_eq!(syllables(word).join("-"), *syl, "{word}");
            assert_eq!(joined(word, &hyphenation_breaks(word)), *text, "{word}");
        }
    }

    #[test]
    fn soft_hyphens_only_in_plain_latin_words() {
        assert_eq!(
            soft_hyphenate("Pertanyaan itu, 2024abc dan kafé."),
            "Per\u{ad}ta\u{ad}nyaan itu, 2024abc dan kafé."
        );
        assert_eq!(soft_hyphenate("anak-anak"), "anak-anak");
    }
}
