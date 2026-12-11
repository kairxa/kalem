use rand::RngExt;

const WORDS_TEXT: &str = include_str!("eff_long.txt");

fn words() -> Vec<&'static str> {
    WORDS_TEXT.lines().collect()
}

fn draw(words: &[&'static str]) -> &'static str {
    words[rand::rng().random_range(0..words.len())]
}

#[must_use]
pub fn passphrase() -> [String; 5] {
    let list = words();
    [
        draw(&list).to_owned(),
        draw(&list).to_owned(),
        draw(&list).to_owned(),
        draw(&list).to_owned(),
        draw(&list).to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_list_is_7776_unique_lines() {
        let list = words();
        assert_eq!(list.len(), 7_776, "the list holds 7,776 words");
        let unique: HashSet<&&str> = list.iter().collect();
        assert_eq!(unique.len(), 7_776, "every word is unique");
        assert!(list.iter().all(|word| !word.is_empty()), "no blank line");
    }

    #[test]
    fn a_passphrase_is_five_list_words() {
        let list = words();
        let first = passphrase();
        assert_eq!(first.len(), 5);
        for word in &first {
            assert!(list.contains(&word.as_str()), "each word is in the list");
        }
        let second = passphrase();
        assert_ne!(first, second, "two draws differ");
    }

    #[test]
    fn two_hundred_draws_all_score_4() {
        use kalem_sync_engine::crypto::strength::password_is_strong;
        for i in 0..200 {
            let text = passphrase().join(" ");
            assert!(
                password_is_strong(&text, ""),
                "draw {i} scores 4 with no login: {text:?}"
            );
            assert!(
                password_is_strong(&text, "layang-layang"),
                "draw {i} scores 4 against a login: {text:?}"
            );
        }
    }
}
