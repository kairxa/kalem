use std::collections::BTreeMap;

use serde_json::value::RawValue;

pub const INT_MAX: u64 = 9_007_199_254_740_991;

pub fn object(bytes: &[u8]) -> Option<BTreeMap<String, Box<RawValue>>> {
    object_raw(std::str::from_utf8(bytes).ok()?)
}

pub fn object_raw(text: &str) -> Option<BTreeMap<String, Box<RawValue>>> {
    serde_json::from_str(text).ok()
}

pub fn array_raw(text: &str) -> Option<Vec<Box<RawValue>>> {
    serde_json::from_str(text).ok()
}

pub fn raw<'a>(map: &'a BTreeMap<String, Box<RawValue>>, field: &str) -> Option<&'a str> {
    map.get(field).map(|value| value.get())
}

pub fn string(map: &BTreeMap<String, Box<RawValue>>, field: &str) -> Option<String> {
    string_raw(raw(map, field)?)
}

pub fn string_raw(text: &str) -> Option<String> {
    serde_json::from_str(text).ok()
}

pub fn integer(map: &BTreeMap<String, Box<RawValue>>, field: &str) -> Option<u64> {
    integer_raw(raw(map, field)?)
}

pub fn integer_raw(text: &str) -> Option<u64> {
    if text.is_empty() {
        return None;
    }
    if text.len() > 1 && text.as_bytes()[0] == b'0' {
        return None;
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u64 = text.parse().ok()?;
    (value <= INT_MAX).then_some(value)
}

pub fn boolean(map: &BTreeMap<String, Box<RawValue>>, field: &str) -> Option<bool> {
    match raw(map, field)? {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

pub fn object_field(
    map: &BTreeMap<String, Box<RawValue>>,
    field: &str,
) -> Option<BTreeMap<String, Box<RawValue>>> {
    object_raw(raw(map, field)?)
}

pub fn array(map: &BTreeMap<String, Box<RawValue>>, field: &str) -> Option<Vec<Box<RawValue>>> {
    array_raw(raw(map, field)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(text: &str) -> BTreeMap<String, Box<RawValue>> {
        object(text.as_bytes()).expect("test JSON holds an object")
    }

    #[test]
    fn integers_are_digits_only() {
        for good in ["0", "1", "42", "9007199254740991"] {
            let text = format!(r#"{{"n":{good}}}"#);
            assert_eq!(
                integer(&map(&text), "n").map(|v| v.to_string()),
                Some(good.to_owned()),
                "{good}"
            );
        }
        for bad in [
            "1.0",
            "-0",
            "-1",
            "9007199254740992",
            "99999999999999999999999",
            "1e3",
            "\"1\"",
            "null",
            "true",
        ] {
            let text = format!(r#"{{"n":{bad}}}"#);
            assert_eq!(integer(&map(&text), "n"), None, "{bad:?}");
        }
        assert_eq!(integer(&map(r#"{"n": 1 }"#), "n"), Some(1));
        assert_eq!(integer(&map(r#"{"m":1}"#), "n"), None);
        assert_eq!(integer_raw("7"), Some(7));
        for bad in ["", "01", "00", "+1", " 1", "1 "] {
            assert_eq!(integer_raw(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn strings_booleans_arrays_and_objects() {
        let top = map(r#"{"s":"a\"b","t":true,"f":false,"a":[1,"x"],"o":{"k":null}}"#);
        assert_eq!(string(&top, "s").as_deref(), Some("a\"b"));
        assert_eq!(string(&top, "t"), None);
        assert_eq!(boolean(&top, "t"), Some(true));
        assert_eq!(boolean(&top, "f"), Some(false));
        assert_eq!(boolean(&top, "s"), None);
        let items = array(&top, "a").expect("an array");
        assert_eq!(items.len(), 2);
        assert_eq!(integer_raw(items[0].get()), Some(1));
        assert_eq!(string_raw(items[1].get()).as_deref(), Some("x"));
        let inner = object_field(&top, "o").expect("an object");
        assert_eq!(raw(&inner, "k"), Some("null"));
        assert_eq!(raw(&top, "missing"), None);
    }

    #[test]
    fn non_objects_are_refused() {
        assert!(object(b"[1]").is_none());
        assert!(object(b"1").is_none());
        assert!(object(b"null").is_none());
        assert!(object(b"{oops").is_none());
        assert!(object(&[0xff, 0xfe]).is_none());
    }
}
