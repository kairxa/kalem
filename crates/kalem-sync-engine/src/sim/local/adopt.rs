use super::*;

pub(super) fn adopt_yaml(bytes: &[u8], id: &str) -> Vec<u8> {
    if !bytes
        .split(|b| *b == b'\n')
        .any(|line| id_value(trim_newline(line)).is_some())
    {
        let mut out = format!("id: {id}\n").into_bytes();
        out.extend_from_slice(bytes);
        return out;
    }
    let mut out = Vec::with_capacity(bytes.len() + 32);
    let mut replaced = false;
    let mut lines = bytes.split(|b| *b == b'\n').peekable();
    while let Some(line) = lines.next() {
        if !replaced && id_value(trim_newline(line)).is_some() {
            out.extend_from_slice(format!("id: {id}").as_bytes());
            if line.ends_with(b"\r") {
                out.push(b'\r');
            }
            replaced = true;
        } else {
            out.extend_from_slice(line);
        }
        if lines.peek().is_some() {
            out.push(b'\n');
        }
    }
    out
}

pub(super) fn adopt_doc(bytes: &[u8], id: &str) -> Vec<u8> {
    let skip = if bytes.starts_with(b"\xEF\xBB\xBF") {
        3
    } else {
        0
    };
    let Some((yaml, newline)) = split_frontmatter(bytes) else {
        let mut out = Vec::with_capacity(bytes.len() + 32);
        out.extend_from_slice(&bytes[..skip]);
        out.extend_from_slice(format!("---\nid: {id}\n---\n").as_bytes());
        out.extend_from_slice(&bytes[skip..]);
        return out;
    };
    if yaml
        .split(|b| *b == b'\n')
        .any(|line| id_value(trim_newline(line)).is_some())
    {
        let start = yaml.as_ptr() as usize - bytes.as_ptr() as usize;
        let end = start + yaml.len();
        let mut out = Vec::with_capacity(bytes.len() + 32);
        out.extend_from_slice(&bytes[..start]);
        let mut replaced = false;
        for (i, line) in yaml.split(|b| *b == b'\n').enumerate() {
            if i > 0 {
                out.push(b'\n');
            }
            let bare = trim_newline(line);
            if !replaced && id_value(bare).is_some() {
                out.extend_from_slice(format!("id: {id}").as_bytes());
                if line.ends_with(b"\r") {
                    out.push(b'\r');
                }
                replaced = true;
            } else {
                out.extend_from_slice(line);
            }
        }
        out.extend_from_slice(&bytes[end..]);
        return out;
    }
    let open = skip + 3 + newline.len();
    let mut out = Vec::with_capacity(bytes.len() + 32);
    out.extend_from_slice(&bytes[..open]);
    out.extend_from_slice(format!("id: {id}{newline}").as_bytes());
    out.extend_from_slice(&bytes[open..]);
    out
}
