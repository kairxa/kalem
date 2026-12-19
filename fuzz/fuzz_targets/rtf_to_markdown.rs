#![no_main]

use std::collections::HashMap;

use kalem_core::import::rtf::{self, Comment};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > 256 * 1024 {
        return;
    }
    let mut comments = HashMap::new();
    let payload = if let Some((&mode, rest)) = data.split_first() {
        if mode & 1 == 1 && rest.len() >= 2 {
            let split = usize::from(rest[0]).min(rest.len() - 1);
            let (note, body) = rest[1..].split_at(split);
            comments.insert(
                "A1".to_string(),
                Comment {
                    footnote: mode & 2 == 2,
                    rtf: note.to_vec(),
                },
            );
            body
        } else {
            rest
        }
    } else {
        data
    };
    let mut count = 0usize;
    let _ = rtf::to_markdown(payload, &comments, &mut |_pic| {
        count += 1;
        (count <= 16).then(|| format!("img-{count}.png"))
    });
});
