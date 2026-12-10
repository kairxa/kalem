use base64::Engine;

use crate::core::export::pdf::bundled_fonts;
use crate::core::model::{
    ComicFormat, ComicMetaPatch, ComicPdfMode, ComicPdfOptions, CompileWarning, MetaPatch,
    PageSide, PageSize, ProjectTemplate, RoughAttachInput,
};
use crate::core::project::Project;

fn tiny_png_bytes() -> Vec<u8> {
    let mut img = image::RgbaImage::new(120, 160);
    for p in img.pixels_mut() {
        *p = image::Rgba([200, 210, 220, 255]);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

#[test]
fn comic_pdf_renders_artist_script_and_rough_storyboard_in_rtl_and_ltr() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("pdf-manga");
    let mut p =
        Project::create_options(&root, "Ink Rain", Some(ProjectTemplate::Comic), Some("en"))
            .unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();

    let b64 = base64::engine::general_purpose::STANDARD.encode(tiny_png_bytes());
    let attached = p
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "p01.png".into(),
                data_b64: b64,
            },
        )
        .unwrap();

    let body = format!(
        "## Page — Opening\n![rough]({})\n\n### Panel\n[wide] Rain falls on the rooftop.\nREN: Ready?\n\n\
         ## Page — Turn\n![rough](../_assets/roughs/missing-page.jpg)\n\n### Panel\n[reveal] #panic(\"not typst\") #import \"/etc/passwd\"\nKAI: Always.\n\n\
         ## Spread — Finale\n\n### Panel\nHuge skyline.\n",
        attached.rel_path
    );
    let doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(&ch_id, &body, &doc.hash).unwrap();

    let script_out = tmp.path().join("artist-script");
    let script_res = p
        .comic_export_pdf(
            &ch_id,
            &ComicPdfOptions {
                mode: ComicPdfMode::ArtistScript,
                page: PageSize::A4,
                spread_pairs: true,
                ..Default::default()
            },
            &script_out,
            bundled_fonts(),
        )
        .unwrap();
    assert!(script_res.path.ends_with(".pdf"));
    assert!(script_res.pages >= 1);
    let script_bytes = std::fs::read(&script_res.path).unwrap();
    assert!(script_bytes.starts_with(b"%PDF-"));

    let rough_out = tmp.path().join("rough-manga-rtl.pdf");
    let rough_res = p
        .comic_export_pdf(
            &ch_id,
            &ComicPdfOptions {
                mode: ComicPdfMode::RoughStoryboard,
                page: PageSize::A4,
                spread_pairs: true,
                ..Default::default()
            },
            &rough_out,
            bundled_fonts(),
        )
        .unwrap();
    assert!(rough_res.pages >= 2);
    assert!(
        rough_res
            .warnings
            .contains(&CompileWarning::ImagesSkipped { count: 1 })
    );
    let rough_bytes = std::fs::read(&rough_res.path).unwrap();
    assert!(rough_bytes.starts_with(b"%PDF-"));

    p.doc_set_meta(
        &ch_id,
        &MetaPatch {
            comic: Some(ComicMetaPatch {
                format: Some(Some(ComicFormat::Comic)),
                first_page_side: Some(Some(PageSide::Right)),
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .unwrap();
    let ltr_out = tmp.path().join("rough-comic-ltr.pdf");
    let ltr_res = p
        .comic_export_pdf(
            &ch_id,
            &ComicPdfOptions {
                mode: ComicPdfMode::RoughStoryboard,
                page: PageSize::Letter,
                spread_pairs: false,
                ..Default::default()
            },
            &ltr_out,
            bundled_fonts(),
        )
        .unwrap();
    assert!(ltr_res.pages >= 3);
    assert!(std::fs::read(&ltr_res.path).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn comic_pdf_warns_on_missing_cjk_glyphs_and_blocks_protected_targets() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("pdf-cjk");
    let mut p =
        Project::create_options(&root, "東京物語", Some(ProjectTemplate::Comic), Some("en"))
            .unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();
    let doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(
        &ch_id,
        "## Page\n\n### Panel\n主人公：雨が降っている。\n",
        &doc.hash,
    )
    .unwrap();

    for bad in [
        "_assets/roughs/out.pdf",
        ".kalem/out.pdf",
        ".git/out.pdf",
        "research/out.pdf",
        "kalem.yaml",
        "timeline.yaml",
    ] {
        assert!(
            p.comic_export_pdf(
                &ch_id,
                &ComicPdfOptions::default(),
                &root.join(bad),
                bundled_fonts(),
            )
            .is_err(),
            "comic_export_pdf must refuse {bad}"
        );
    }

    let out = tmp.path().join("cjk-script.pdf");
    let res = p
        .comic_export_pdf(&ch_id, &ComicPdfOptions::default(), &out, bundled_fonts())
        .unwrap();
    assert!(res.pages >= 1);
    assert!(res.warnings.contains(&CompileWarning::GlyphsMissing {
        script: "CJK".into()
    }));
}

#[test]
fn comic_pdf_skips_bmp_polyglot_symlinked_roughs_and_verifies_spread_order_and_overflow() {
    use crate::core::export::pdf::comic::{ComicPdfInput, build_rows_json};
    use crate::core::storyboard;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("pdf-hardening");
    let mut p =
        Project::create_options(&root, "Hujan", Some(ProjectTemplate::Comic), Some("id")).unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();

    let roughs_dir = root.join("_assets/roughs");
    std::fs::create_dir_all(&roughs_dir).unwrap();
    let mut bmp_buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::new(32, 32))
        .write_to(&mut bmp_buf, image::ImageFormat::Bmp)
        .unwrap();
    std::fs::write(roughs_dir.join("fake-bmp.jpg"), bmp_buf.into_inner()).unwrap();

    let b64 = base64::engine::general_purpose::STANDARD.encode(tiny_png_bytes());
    let valid = p
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "real.png".into(),
                data_b64: b64,
            },
        )
        .unwrap();

    let mut dense_panels = String::new();
    for i in 1..=10 {
        dense_panels.push_str(&format!(
            "\n### Panel\n[wide] Panel {i} with long action beats and dialogue to verify clean page breaking across PDF pages.\nREN: Dialogue line {i} that spans multiple sentences so a 10-panel card exceeds one landscape sheet.\n"
        ));
    }
    let body = format!(
        "## Page — Lead\n![rough]({})\n\n### Panel\nFirst.\n\n\
         ## Page — FakeBmp\n![rough](../_assets/roughs/fake-bmp.jpg)\n{}\n\
         ## Page — Third\n\n### Panel\nThird.\n",
        valid.rel_path, dense_panels
    );
    let doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(&ch_id, &body, &doc.hash).unwrap();

    let opts = ComicPdfOptions {
        mode: ComicPdfMode::RoughStoryboard,
        page: PageSize::A4,
        spread_pairs: true,
        ..Default::default()
    };
    let out = tmp.path().join("hardened.pdf");
    let res = p
        .comic_export_pdf(&ch_id, &opts, &out, bundled_fonts())
        .unwrap();
    assert!(res.pages >= 3);
    assert!(
        res.warnings
            .contains(&CompileWarning::ImagesSkipped { count: 1 })
    );
    assert!(std::fs::read(&res.path).unwrap().starts_with(b"%PDF-"));

    let parsed = storyboard::parse(&body, &[]);
    let rtl_laid = storyboard::layout(&parsed, ComicFormat::Manga, PageSide::Right, 1, None);
    let rtl_input = ComicPdfInput {
        doc_id: &ch_id,
        doc_path: "manuscript/01-chapter-1.md",
        title: "Hujan",
        lang: "id",
        project_root: &root,
        roughs_dir_safe: true,
        format: ComicFormat::Manga,
        first_page_side: PageSide::Right,
        first_folio: 1,
        body: &body,
        codex_names: &[],
        options: &opts,
    };
    let mut imgs = Vec::new();
    let mut skipped = 0;
    let rtl_rows = build_rows_json(&rtl_input, &parsed, &rtl_laid, &mut imgs, &mut skipped);
    assert_eq!(skipped, 1);
    assert_eq!(imgs.len(), 1);
    let row0_slots = rtl_rows[0]["slots"].as_array().unwrap();
    assert_eq!(row0_slots.len(), 2);
    assert_eq!(row0_slots[0]["heading"], "hlm. 2 — FakeBmp");
    assert_eq!(row0_slots[1]["heading"], "hlm. 1 — Lead");
    assert_eq!(row0_slots[1]["rough_file"], "/roughs/rough-0.jpg");

    let ltr_laid = storyboard::layout(&parsed, ComicFormat::Comic, PageSide::Left, 1, None);
    let mut imgs_ltr = Vec::new();
    let mut skipped_ltr = 0;
    let ltr_rows = build_rows_json(
        &rtl_input,
        &parsed,
        &ltr_laid,
        &mut imgs_ltr,
        &mut skipped_ltr,
    );
    let ltr_slots = ltr_rows[0]["slots"].as_array().unwrap();
    assert_eq!(ltr_slots[0]["heading"], "hlm. 1 — Lead");
    assert_eq!(ltr_slots[1]["heading"], "hlm. 2 — FakeBmp");

    let unsafe_input = ComicPdfInput {
        roughs_dir_safe: false,
        ..rtl_input
    };
    let mut imgs_unsafe = Vec::new();
    let mut skipped_unsafe = 0;
    let _ = build_rows_json(
        &unsafe_input,
        &parsed,
        &rtl_laid,
        &mut imgs_unsafe,
        &mut skipped_unsafe,
    );
    assert!(imgs_unsafe.is_empty());
    assert_eq!(skipped_unsafe, 2);

    let cont_body = "## Page — Dialogue\n\n### Panel\n[wide] Rain pours.\nREN (whisper): Neither is she.\n  Not even a single headlight.\nCAPTION: Midnight.\nSFX: ZAAAAA\n";
    let cont_parsed = storyboard::parse(cont_body, &[]);
    let cont_laid = storyboard::layout(&cont_parsed, ComicFormat::Manga, PageSide::Right, 1, None);
    let cont_input = ComicPdfInput {
        body: cont_body,
        ..rtl_input
    };
    let mut imgs_c = Vec::new();
    let mut skipped_c = 0;
    let cont_rows = build_rows_json(
        &cont_input,
        &cont_parsed,
        &cont_laid,
        &mut imgs_c,
        &mut skipped_c,
    );
    let lines = cont_rows[0]["slots"][0]["panels"][0]["lines"]
        .as_array()
        .unwrap();
    assert_eq!(lines[0]["text"], "[wide] Rain pours.");
    assert_eq!(lines[1]["prefix"], "REN (whisper): ");
    assert_eq!(
        lines[1]["text"],
        "Neither is she.\nNot even a single headlight."
    );
    assert_eq!(lines[2]["prefix"], "CAPTION: ");
    assert_eq!(lines[2]["text"], "Midnight.");
    assert_eq!(lines[3]["prefix"], "SFX: ");
    assert_eq!(lines[3]["text"], "ZAAAAA");
}
