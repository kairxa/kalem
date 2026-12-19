#![no_main]

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::sync::{Mutex, OnceLock};

use kalem_core::packs::{extract_id_grammar_from_zip, extract_wasm_from_zip};
use kalem_core::project::backup::zip_check::preflight_zip;
use libfuzzer_sys::fuzz_target;

fn temp_file() -> &'static Mutex<File> {
    static FILE: OnceLock<Mutex<File>> = OnceLock::new();
    FILE.get_or_init(|| Mutex::new(tempfile::tempfile().expect("tempfile")))
}

fuzz_target!(|data: &[u8]| {
    if data.len() > 256 * 1024 {
        return;
    }
    let _ = extract_id_grammar_from_zip(data);
    let _ = extract_wasm_from_zip(data);
    let mut file = temp_file().lock().unwrap_or_else(|e| e.into_inner());
    let _ = file.set_len(0);
    if file.seek(SeekFrom::Start(0)).is_ok()
        && file.write_all(data).is_ok()
        && file.seek(SeekFrom::Start(0)).is_ok()
    {
        let _ = preflight_zip(&mut file);
    }
});
