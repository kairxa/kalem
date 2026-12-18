use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::tests::{build_zip_bytes, minimal_valid_kalem_yaml};
use super::zip_check::{MAX_BACKUP_ZIP_BYTES, MAX_YAML_BYTES};
use super::{export_project_zip, validate_backup_zip};
use crate::Error;
use crate::project::format::PROJECT_FILE;

#[test]
fn adversarial_archives_are_rejected() {
    let tmp = TempDir::new().unwrap();
    let yaml = minimal_valid_kalem_yaml("abcd1234", "Bad");

    let cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "zip_slip",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("../escape.md", b"x", CompressionMethod::Stored),
            ]),
        ),
        (
            "backslash",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript\\a.md", b"x", CompressionMethod::Stored),
            ]),
        ),
        (
            "windows_unsafe_chars",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/a<b.md", b"x", CompressionMethod::Stored),
            ]),
        ),
        (
            "windows_device_name",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/CON.md", b"x", CompressionMethod::Stored),
            ]),
        ),
        (
            "case_collision",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/Scene.md", b"a", CompressionMethod::Stored),
                ("manuscript/scene.md", b"b", CompressionMethod::Stored),
            ]),
        ),
        (
            "file_vs_dir_prefix",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/ch1", b"file", CompressionMethod::Stored),
                ("manuscript/ch1/s1.md", b"doc", CompressionMethod::Stored),
            ]),
        ),
        (
            "forbidden_git_under_wrapper",
            build_zip_bytes(&[
                (
                    "wrap/kalem.yaml",
                    yaml.as_bytes(),
                    CompressionMethod::Stored,
                ),
                ("wrap/manuscript/a.md", b"ok", CompressionMethod::Stored),
                (
                    "wrap/.git/hooks/post-checkout",
                    b"evil",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
        (
            "forbidden_kalem_conflicts",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
                (".kalem/conflicts/x.md", b"bad", CompressionMethod::Stored),
            ]),
        ),
        (
            "wrong_format_version",
            build_zip_bytes(&[
                (
                    "kalem.yaml",
                    b"format: 99\nid: abcd1234\ntitle: Bad\n",
                    CompressionMethod::Stored,
                ),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
            ]),
        ),
        (
            "missing_manuscript",
            build_zip_bytes(&[("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored)]),
        ),
        (
            "invalid_utf8_markdown",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "research/BAD.MARKDOWN",
                    &[0xff, 0xfe, 0xfd],
                    CompressionMethod::Stored,
                ),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
            ]),
        ),
        (
            "duplicate_doc_id",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "manuscript/a.md",
                    b"---\nid: dup00001\n---\na",
                    CompressionMethod::Stored,
                ),
                (
                    "manuscript/b.md",
                    b"---\nid: dup00001\n---\nb",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
        (
            "reserved_research_folder_id",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "manuscript/a.md",
                    b"---\nid: research-folder\n---\na",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
        (
            "undeclared_disk_custom_codex_id_collision",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "codex/custom/creatures/dragon.md",
                    b"---\nid: drag0001\n---\nd",
                    CompressionMethod::Stored,
                ),
                (
                    "manuscript/a.md",
                    b"---\nid: codex-custom-creatures\n---\na",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
        (
            "invalid_id_chars",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "manuscript/a.md",
                    b"---\nid: bad id!\n---\na",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
        (
            "oversized_kalem_yaml",
            build_zip_bytes(&[
                (
                    "kalem.yaml",
                    &vec![b'a'; (MAX_YAML_BYTES + 10) as usize],
                    CompressionMethod::Deflated,
                ),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
            ]),
        ),
        (
            "oversized_folder_yaml",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "manuscript/_folder.yaml",
                    &vec![b'a'; (MAX_YAML_BYTES + 10) as usize],
                    CompressionMethod::Deflated,
                ),
            ]),
        ),
        (
            "invalid_collections_mapping",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "collections.yaml",
                    b"collections:\n  - id: c1\n",
                    CompressionMethod::Stored,
                ),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
            ]),
        ),
        (
            "invalid_timeline_scalar",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "timeline.yaml",
                    b"not-a-timeline-mapping",
                    CompressionMethod::Stored,
                ),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
            ]),
        ),
        (
            "nested_research_env",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
                ("research/.env", b"SECRET=1", CompressionMethod::Stored),
            ]),
        ),
        (
            "nested_research_kalem",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
                (
                    "research/.kalem/local/secret.json",
                    b"{}",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
        (
            "nested_templates_gitattributes",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/a.md", b"ok", CompressionMethod::Stored),
                (
                    "templates/.gitattributes",
                    b"* text=auto\n",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
        (
            "implicit_custom_codex_binary_reserved_id_collision",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                (
                    "codex/custom/creatures/ref.png",
                    b"\x89PNG",
                    CompressionMethod::Stored,
                ),
                (
                    "manuscript/a.md",
                    b"---\nid: codex-custom-creatures\n---\na",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
        (
            "unicode_nfc_collision",
            build_zip_bytes(&[
                ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
                ("manuscript/caf\u{00e9}.md", b"a", CompressionMethod::Stored),
                (
                    "manuscript/cafe\u{0301}.md",
                    b"b",
                    CompressionMethod::Stored,
                ),
            ]),
        ),
    ];

    for (label, bytes) in cases {
        let p = tmp.path().join(format!("{label}.zip"));
        fs::write(&p, bytes).unwrap();
        assert!(
            validate_backup_zip(&p).is_err(),
            "expected adversarial archive `{label}` to be rejected"
        );
    }

    let mut crc_bad = build_zip_bytes(&[
        ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
        ("manuscript/a.md", b"hello world", CompressionMethod::Stored),
    ]);
    let pos = crc_bad
        .windows(11)
        .position(|w| w == b"hello world")
        .unwrap();
    crc_bad[pos] ^= 0xff;
    let crc_path = tmp.path().join("crc_bad.zip");
    fs::write(&crc_path, crc_bad).unwrap();
    assert!(validate_backup_zip(&crc_path).is_err());

    let valid = build_zip_bytes(&[
        ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
        ("manuscript/a.md", b"ok", CompressionMethod::Stored),
    ]);
    let mut sfx = b"SFX_PREFIX".to_vec();
    sfx.extend_from_slice(&valid);
    let sfx_path = tmp.path().join("sfx.zip");
    fs::write(&sfx_path, sfx).unwrap();
    assert!(validate_backup_zip(&sfx_path).is_err());

    let mut forged_tail = valid.clone();
    forged_tail.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    forged_tail.extend_from_slice(&[0u8; 18]);
    let forged_path = tmp.path().join("forged_tail.zip");
    fs::write(&forged_path, forged_tail).unwrap();
    assert!(validate_backup_zip(&forged_path).is_err());

    let mut symlink_zip = std::io::Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut symlink_zip);
        zw.start_file("kalem.yaml", SimpleFileOptions::default())
            .unwrap();
        zw.write_all(yaml.as_bytes()).unwrap();
        zw.add_symlink(
            "manuscript/link.md",
            "/etc/passwd",
            SimpleFileOptions::default(),
        )
        .unwrap();
        zw.finish().unwrap();
    }
    let sym_path = tmp.path().join("symlink_mode.zip");
    fs::write(&sym_path, symlink_zip.into_inner()).unwrap();
    assert!(validate_backup_zip(&sym_path).is_err());

    let patch_raw_zip = |mut raw: Vec<u8>,
                         extra: &[u8],
                         flags: u16,
                         method: u16,
                         slack: &[u8],
                         duplicate_cd: bool,
                         zip64_sentinel: bool,
                         overlap_lfh: bool,
                         cd_lfh_mismatch: bool|
     -> Vec<u8> {
        let eocd_pos = raw
            .windows(4)
            .rposition(|w| w == 0x0605_4b50u32.to_le_bytes())
            .unwrap();
        let cd_off =
            u32::from_le_bytes(raw[eocd_pos + 16..eocd_pos + 20].try_into().unwrap()) as usize;
        let cd_size =
            u32::from_le_bytes(raw[eocd_pos + 12..eocd_pos + 16].try_into().unwrap()) as usize;
        let mut cd = raw[cd_off..cd_off + cd_size].to_vec();
        let mut body = raw[..cd_off].to_vec();
        if !extra.is_empty() {
            let name_len = u16::from_le_bytes(cd[28..30].try_into().unwrap()) as usize;
            let orig_extra = u16::from_le_bytes(cd[30..32].try_into().unwrap()) as usize;
            let new_extra = (orig_extra + extra.len()) as u16;
            cd[30..32].copy_from_slice(&new_extra.to_le_bytes());
            let insert_at = 46 + name_len + orig_extra;
            cd.splice(insert_at..insert_at, extra.iter().copied());
        }
        if flags != 0 {
            cd[8..10].copy_from_slice(&flags.to_le_bytes());
            body[6..8].copy_from_slice(&flags.to_le_bytes());
        }
        if method != 0 {
            cd[10..12].copy_from_slice(&method.to_le_bytes());
            body[8..10].copy_from_slice(&method.to_le_bytes());
        }
        if cd_lfh_mismatch {
            cd[16] ^= 0x01;
        }
        if overlap_lfh {
            let first_rec_len = 46
                + usize::from(u16::from_le_bytes(cd[28..30].try_into().unwrap()))
                + usize::from(u16::from_le_bytes(cd[30..32].try_into().unwrap()))
                + usize::from(u16::from_le_bytes(cd[32..34].try_into().unwrap()));
            cd[first_rec_len + 42..first_rec_len + 46].copy_from_slice(&0u32.to_le_bytes());
        }
        if duplicate_cd {
            let first_rec_len = 46
                + usize::from(u16::from_le_bytes(cd[28..30].try_into().unwrap()))
                + usize::from(u16::from_le_bytes(cd[30..32].try_into().unwrap()))
                + usize::from(u16::from_le_bytes(cd[32..34].try_into().unwrap()));
            let first_rec = cd[..first_rec_len].to_vec();
            cd.extend_from_slice(&first_rec);
        }
        body.extend_from_slice(slack);
        let new_cd_off = body.len() as u32;
        let new_cd_size = cd.len() as u32;
        let mut eocd = raw[eocd_pos..].to_vec();
        if duplicate_cd {
            let cnt = u16::from_le_bytes(eocd[10..12].try_into().unwrap()) + 1;
            eocd[8..10].copy_from_slice(&cnt.to_le_bytes());
            eocd[10..12].copy_from_slice(&cnt.to_le_bytes());
        }
        eocd[12..16].copy_from_slice(&new_cd_size.to_le_bytes());
        eocd[16..20].copy_from_slice(&new_cd_off.to_le_bytes());
        if zip64_sentinel {
            eocd[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        }
        raw.clear();
        raw.extend_from_slice(&body);
        raw.extend_from_slice(&cd);
        raw.extend_from_slice(&eocd);
        raw
    };

    let embedded_inner = build_zip_bytes(&[
        ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
        ("manuscript/a.md", b"embedded", CompressionMethod::Stored),
    ]);
    let outer_with_embedded = build_zip_bytes(&[
        ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
        (
            "research/inner.zip",
            &embedded_inner,
            CompressionMethod::Stored,
        ),
    ]);

    let raw_cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "extra_zip64_0001",
            patch_raw_zip(
                valid.clone(),
                &[0x01, 0x00, 0x00, 0x00],
                0,
                0,
                &[],
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "extra_unicode_path_7075",
            patch_raw_zip(
                valid.clone(),
                &[0x75, 0x70, 0x00, 0x00],
                0,
                0,
                &[],
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "extra_unicode_comment_6375",
            patch_raw_zip(
                valid.clone(),
                &[0x75, 0x63, 0x00, 0x00],
                0,
                0,
                &[],
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "extra_winzip_aes_9901",
            patch_raw_zip(
                valid.clone(),
                &[0x01, 0x99, 0x00, 0x00],
                0,
                0,
                &[],
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "extra_empty_extended_timestamp_with_embedded_zip",
            patch_raw_zip(
                outer_with_embedded,
                &[0x55, 0x54, 0x00, 0x00],
                0,
                0,
                &[],
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "extra_bad_ntfs",
            patch_raw_zip(
                valid.clone(),
                &[0x0a, 0x00, 0x02, 0x00, 0x00, 0x00],
                0,
                0,
                &[],
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "flags_encrypted_bit0",
            patch_raw_zip(
                valid.clone(),
                &[],
                0x0001,
                0,
                &[],
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "flags_data_descriptor_bit3",
            patch_raw_zip(
                valid.clone(),
                &[],
                0x0008,
                0,
                &[],
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "unsupported_method_99",
            patch_raw_zip(valid.clone(), &[], 0, 99, &[], false, false, false, false),
        ),
        (
            "slack_gap_before_cd",
            patch_raw_zip(
                valid.clone(),
                &[],
                0,
                0,
                b"SLACK",
                false,
                false,
                false,
                false,
            ),
        ),
        (
            "duplicate_raw_cd_name",
            patch_raw_zip(valid.clone(), &[], 0, 0, &[], true, false, false, false),
        ),
        (
            "zip64_sentinel_eocd",
            patch_raw_zip(valid.clone(), &[], 0, 0, &[], false, true, false, false),
        ),
        (
            "overlapping_lfh_spans",
            patch_raw_zip(valid.clone(), &[], 0, 0, &[], false, false, true, false),
        ),
        (
            "cd_lfh_crc_mismatch",
            patch_raw_zip(valid.clone(), &[], 0, 0, &[], false, false, false, true),
        ),
    ];
    for (label, bytes) in raw_cases {
        let p = tmp.path().join(format!("{label}.zip"));
        fs::write(&p, bytes).unwrap();
        let mut f = File::open(&p).unwrap();
        assert!(
            super::zip_check::preflight_zip(&mut f).is_err(),
            "expected preflight_zip itself to reject raw archive `{label}` before ZipArchive::new"
        );
        assert!(
            validate_backup_zip(&p).is_err(),
            "expected raw adversarial archive `{label}` to be rejected"
        );
    }

    let bomb_zip = build_zip_bytes(&[
        ("kalem.yaml", yaml.as_bytes(), CompressionMethod::Stored),
        ("manuscript/a.md", b"ok", CompressionMethod::Stored),
        (
            "manuscript/bomb.md",
            &vec![b'x'; (super::zip_check::MAX_TEXT_TOTAL_BYTES as usize) + 1024],
            CompressionMethod::Deflated,
        ),
    ]);
    let bomb_path = tmp.path().join("text_bomb.zip");
    fs::write(&bomb_path, bomb_zip).unwrap();
    assert!(matches!(
        validate_backup_zip(&bomb_path),
        Err(Error::BackupTooLarge)
    ));

    let big_proj = tmp.path().join("big_export_book");
    fs::create_dir_all(big_proj.join("manuscript")).unwrap();
    fs::write(big_proj.join(PROJECT_FILE), yaml.as_bytes()).unwrap();
    fs::write(
        big_proj.join("manuscript/_folder.yaml"),
        vec![b'a'; (MAX_YAML_BYTES + 16) as usize],
    )
    .unwrap();
    let big_out = tmp.path().join("big_out.zip");
    assert!(matches!(
        export_project_zip(&big_proj, &big_out),
        Err(Error::BackupTooLarge)
    ));

    let mut tiny_bw = super::zip_check::BoundedWriter::new(std::io::Cursor::new(Vec::new()), 10);
    let mut tiny_zw = ZipWriter::new(&mut tiny_bw);
    let start_err = tiny_zw
        .start_file(
            "manuscript/a.md",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap_err();
    assert!(matches!(
        super::map_zip_err(start_err, Path::new("out.zip")),
        Error::BackupTooLarge
    ));

    let _ = MAX_BACKUP_ZIP_BYTES;
}
