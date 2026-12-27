pub mod imported;

use crate::model::SystemFont;

pub fn families_from(faces: impl IntoIterator<Item = (String, bool)>) -> Vec<SystemFont> {
    let mut by_key: std::collections::BTreeMap<String, SystemFont> = Default::default();
    for (family, monospace) in faces {
        let family = family.trim().to_string();
        if family.is_empty() || family.starts_with('.') {
            continue;
        }
        let key = family.to_lowercase();
        by_key
            .entry(key)
            .and_modify(|f| f.monospace &= monospace)
            .or_insert(SystemFont { family, monospace });
    }
    by_key.into_values().collect()
}

pub fn families(db: &fontdb::Database) -> Vec<SystemFont> {
    families_from(db.faces().filter_map(|face| {
        let (name, _) = face.families.first()?;
        Some((name.clone(), face.monospaced))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(family: &str, monospace: bool) -> SystemFont {
        SystemFont {
            family: family.into(),
            monospace,
        }
    }

    #[test]
    fn one_entry_per_family_sorted_case_insensitively() {
        let faces = [
            ("Georgia", false),
            ("consolas", true),
            ("Georgia", false),
            ("Arial", false),
            ("  ", false),
            (".SF NS", false),
        ];
        let got = families_from(faces.iter().map(|(n, m)| (n.to_string(), *m)));
        assert_eq!(
            got,
            vec![f("Arial", false), f("consolas", true), f("Georgia", false)]
        );
    }

    #[test]
    fn a_family_is_monospace_only_if_every_face_is() {
        let got = families_from([("Mixed".to_string(), true), ("Mixed".to_string(), false)]);
        assert_eq!(got, vec![f("Mixed", false)]);
    }

    #[test]
    fn the_system_scan_lists_installed_families() {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        if db.is_empty() {
            eprintln!("skipped: no system fonts found on this machine");
            return;
        }
        let list = families(&db);
        assert!(!list.is_empty());
        let mut sorted = list.clone();
        sorted.sort_by_key(|f| f.family.to_lowercase());
        assert_eq!(list, sorted);
    }

    #[test]
    fn an_empty_database_lists_nothing() {
        assert!(families(&fontdb::Database::new()).is_empty());
    }
}
