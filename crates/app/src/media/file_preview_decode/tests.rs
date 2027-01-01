use std::sync::Arc;

use super::*;
use crate::bridge::{archive::PreviewArchiveSource, gma::PreviewArchive};
use crate::generation::Generation;
use crate::test_support::GmaFixtureBuilder;
use crate::theme::ThemeVariant;

fn test_tokens() -> Tokens {
    Tokens::dark()
}

fn request(path: &str, bytes: &[u8]) -> PreviewRequest {
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Fixture")
            .entry(path, bytes.to_vec())
            .build(),
    )
    .expect("fixture archive should load");

    PreviewRequest {
        request_id: Generation::from_raw(1),
        archive: PreviewArchiveSource::from_gma(Arc::new(archive)),
        entry_path: path.to_owned(),
        display_name: path.rsplit('/').next().unwrap_or(path).to_owned(),
        size_bytes: bytes.len() as u64,
        crc32: 0,
        bypass_size_limits: false,
    }
}

fn request_from_archive(
    archive: PreviewArchive,
    path: String,
    size_bytes: u64,
    crc32: u32,
) -> PreviewRequest {
    let display_name = path.rsplit('/').next().unwrap_or(&path).to_owned();
    PreviewRequest {
        request_id: Generation::from_raw(1),
        archive: PreviewArchiveSource::from_gma(Arc::new(archive)),
        entry_path: path,
        display_name,
        size_bytes,
        crc32,
        bypass_size_limits: false,
    }
}

#[test]
fn maps_and_particle_files_show_metadata_without_reading_the_entry() {
    for path in ["maps/missing.bsp", "particles/missing.pcf"] {
        let mut binary = request("materials/example.vmt", b"");
        binary.entry_path = path.to_owned();
        let data = load_preview_data(binary, &test_tokens(), None).unwrap();
        assert_eq!(data.entry_path, path);
        assert!(matches!(
            data.content,
            PreviewContent::Info {
                reason: InfoReason::Binary
            }
        ));
    }
}

#[test]
fn classification_table_matches_expected_extensions() {
    let previewable = |path: &str| match classify_entry_path(path) {
        EntryClass::Previewable(class) => Some(class),
        EntryClass::ModelCompanion => None,
    };

    assert_eq!(
        previewable("lua/autorun/init.lua"),
        Some(PreviewClass::Code {
            syntax: CodeSyntax::Glua
        })
    );
    assert_eq!(
        previewable("data/config.JSON"),
        Some(PreviewClass::Code {
            syntax: CodeSyntax::Json
        })
    );
    assert_eq!(
        previewable("materials/icon.vmt"),
        Some(PreviewClass::Code {
            syntax: CodeSyntax::Vmt
        })
    );
    assert_eq!(
        previewable("materials/icon.vtf"),
        Some(PreviewClass::Image(ImageClass::Vtf))
    );
    assert_eq!(
        previewable("models/props_c17/oildrum001.mdl"),
        Some(PreviewClass::Model)
    );
    for companion in [
        "models/props_c17/oildrum001.vvd",
        "models/props_c17/oildrum001.dx90.vtx",
        "models/props_c17/oildrum001.dx80.vtx",
        "models/props_c17/oildrum001.phy",
        "models/props_c17/oildrum001.ani",
    ] {
        assert_eq!(
            classify_entry_path(companion),
            EntryClass::ModelCompanion,
            "{companion} must route through its parent .mdl"
        );
    }
    assert_eq!(
        previewable("maps/gm_construct.bsp"),
        Some(PreviewClass::Info)
    );
    assert_eq!(
        previewable("materials/icon.png"),
        Some(PreviewClass::Image(ImageClass::Encoded))
    );
    assert_eq!(previewable("sound/music.wav"), Some(PreviewClass::Audio));
    assert_eq!(previewable("sound/music.MP3"), Some(PreviewClass::Audio));
    assert_eq!(previewable("sound/music.ogg"), Some(PreviewClass::Audio));
    assert_eq!(
        previewable("resource/fonts/menu.TTF"),
        Some(PreviewClass::Font)
    );
    assert_eq!(
        previewable("models/test/thing.dx90.ctx"),
        Some(PreviewClass::Info)
    );
    assert_eq!(previewable("bin/blob.dat"), Some(PreviewClass::Info));
}

#[test]
fn vmt_highlighting_tracks_shader_keys_values_groups_and_comments() {
    let tokens = Tokens::for_variant(ThemeVariant::ClassicSource);
    let palette = VmtHighlightPalette::from_tokens(&tokens);
    assert_ne!(palette.shader, palette.key);
    let source_lines = vec![
        "// leading comment".to_owned(),
        "Patch".to_owned(),
        "{".to_owned(),
        "    include \"materials/base.vmt\" // trailing".to_owned(),
        "    Insert".to_owned(),
        "    {".to_owned(),
        "        surfaceprop metal".to_owned(),
        "        \"$basetexture\" \"brick/wall01\"".to_owned(),
        "    }".to_owned(),
        "}".to_owned(),
    ];

    let highlighted = vmt_highlighted_lines(&source_lines, &tokens);

    assert_eq!(highlighted.len(), source_lines.len());
    for (line, source) in highlighted.iter().zip(&source_lines) {
        assert_eq!(code_line_text(line), *source);
    }
    assert_eq!(
        exact_span_color(&highlighted[0], "// leading comment"),
        Some(Some(palette.comment))
    );
    assert_eq!(
        exact_span_color(&highlighted[1], "Patch"),
        Some(Some(palette.shader))
    );
    assert_eq!(
        exact_span_color(&highlighted[2], "{"),
        Some(Some(palette.punctuation))
    );
    assert_eq!(
        exact_span_color(&highlighted[3], "include"),
        Some(Some(palette.key))
    );
    assert_eq!(
        exact_span_color(&highlighted[3], "\"materials/base.vmt\""),
        Some(Some(palette.value))
    );
    assert_eq!(
        exact_span_color(&highlighted[3], "// trailing"),
        Some(Some(palette.comment))
    );
    assert_eq!(
        exact_span_color(&highlighted[4], "Insert"),
        Some(Some(palette.group))
    );
    assert_eq!(
        exact_span_color(&highlighted[6], "surfaceprop"),
        Some(Some(palette.key))
    );
    assert_eq!(
        exact_span_color(&highlighted[6], "metal"),
        Some(Some(palette.value))
    );
    assert_eq!(
        exact_span_color(&highlighted[7], "\"$basetexture\""),
        Some(Some(palette.key))
    );
    assert_eq!(
        exact_span_color(&highlighted[7], "\"brick/wall01\""),
        Some(Some(palette.value))
    );
}

#[test]
fn vmt_highlighting_keeps_unterminated_quotes_line_local() {
    let tokens = test_tokens();
    let palette = VmtHighlightPalette::from_tokens(&tokens);
    let source_lines = vec![
        "VertexLitGeneric".to_owned(),
        "{".to_owned(),
        "    $basetexture \"unfinished".to_owned(),
        "    surfaceprop metal".to_owned(),
    ];

    let highlighted = vmt_highlighted_lines(&source_lines, &tokens);

    assert_eq!(
        exact_span_color(&highlighted[2], "$basetexture"),
        Some(Some(palette.key))
    );
    assert_eq!(
        exact_span_color(&highlighted[2], "\"unfinished"),
        Some(Some(palette.value))
    );
    assert_eq!(
        exact_span_color(&highlighted[3], "surfaceprop"),
        Some(Some(palette.key))
    );
    assert_eq!(
        exact_span_color(&highlighted[3], "metal"),
        Some(Some(palette.value))
    );
}

#[test]
fn glua_highlighting_tracks_multiline_constructs_and_language_tokens() {
    let tokens = Tokens::for_variant(ThemeVariant::ClassicSource);
    let palette = CodeHighlightPalette::from_tokens(&tokens);
    let source_lines = vec![
        "local answer = 0x2A + 1.5e2".to_owned(),
        "local text = [=[hello".to_owned(),
        "world]=] .. \"done -- still string\" -- trailing".to_owned(),
        "--[==[block".to_owned(),
        "not closed ]=]".to_owned(),
        "closed]==] return true, nil, false".to_owned(),
        "function render(self, café) end".to_owned(),
    ];

    let highlighted = glua_highlighted_lines(&source_lines, &tokens);

    assert_eq!(highlighted.len(), source_lines.len());
    for (line, source) in highlighted.iter().zip(&source_lines) {
        assert_eq!(code_line_text(line), *source);
    }
    assert_eq!(
        exact_span_color(&highlighted[0], "local"),
        Some(Some(palette.keyword))
    );
    assert_eq!(
        exact_span_color(&highlighted[0], "0x2A"),
        Some(Some(palette.number))
    );
    assert_eq!(
        exact_span_color(&highlighted[0], "1.5e2"),
        Some(Some(palette.number))
    );
    assert_eq!(
        exact_span_color(&highlighted[1], "[=[hello"),
        Some(Some(palette.string))
    );
    assert_eq!(
        exact_span_color(&highlighted[2], "world]=]"),
        Some(Some(palette.string))
    );
    assert_eq!(
        exact_span_color(&highlighted[2], "-- trailing"),
        Some(Some(palette.comment))
    );
    assert_eq!(
        exact_span_color(&highlighted[4], "not closed ]=]"),
        Some(Some(palette.comment))
    );
    assert_eq!(
        exact_span_color(&highlighted[5], "return"),
        Some(Some(palette.keyword))
    );
    assert_eq!(
        exact_span_color(&highlighted[5], "true"),
        Some(Some(palette.number))
    );
    assert_eq!(
        exact_span_color(&highlighted[6], "render"),
        Some(Some(palette.function))
    );
}

#[test]
fn json_highlighting_preserves_utf8_numbers_literals_and_line_local_strings() {
    let tokens = Tokens::for_variant(ThemeVariant::ClassicSource);
    let palette = CodeHighlightPalette::from_tokens(&tokens);
    let source_lines = vec![
        "{\"title\":\"café\",\"count\":-12.5e+2,\"enabled\":true,\"missing\":null}".to_owned(),
        "{\"broken\":\"value".to_owned(),
        "{\"next\":false}".to_owned(),
    ];

    let highlighted = json_highlighted_lines(&source_lines, &tokens);

    for (line, source) in highlighted.iter().zip(&source_lines) {
        assert_eq!(code_line_text(line), *source);
    }
    assert_eq!(
        exact_span_color(&highlighted[0], "title"),
        Some(Some(palette.string))
    );
    assert_eq!(
        exact_span_color(&highlighted[0], "café"),
        Some(Some(palette.string))
    );
    assert_eq!(
        exact_span_color(&highlighted[0], "-12.5e+2"),
        Some(Some(palette.number))
    );
    assert_eq!(
        exact_span_color(&highlighted[0], "true"),
        Some(Some(palette.number))
    );
    assert_eq!(
        exact_span_color(&highlighted[0], "null"),
        Some(Some(palette.number))
    );
    assert_eq!(
        exact_span_color(&highlighted[1], "value"),
        Some(Some(palette.string))
    );
    assert_eq!(
        exact_span_color(&highlighted[2], "false"),
        Some(Some(palette.number))
    );
}

fn code_line_text(line: &CodeLine) -> String {
    line.iter()
        .map(|span| span.text.as_str())
        .collect::<String>()
}

fn exact_span_color(line: &CodeLine, text: &str) -> Option<Option<[u8; 4]>> {
    line.iter()
        .find(|span| span.text == text)
        .map(|span| span.color)
}

#[test]
fn model_companion_parent_path_strips_model_sidecar_suffixes() {
    assert_eq!(
        model_companion_parent_path("models/test/thing.vvd").as_deref(),
        Some("models/test/thing.mdl")
    );
    assert_eq!(
        model_companion_parent_path("models/test/thing.dx90.vtx").as_deref(),
        Some("models/test/thing.mdl")
    );
    assert_eq!(
        model_companion_parent_path("models/test/thing.dx80.vtx").as_deref(),
        Some("models/test/thing.mdl")
    );
    assert_eq!(
        model_companion_parent_path("models/test/thing.vtx").as_deref(),
        Some("models/test/thing.mdl")
    );
    assert_eq!(
        model_companion_parent_path("models/test/thing.PHY").as_deref(),
        Some("models/test/thing.mdl")
    );
    assert_eq!(model_companion_parent_path("models/test/thing.ctx"), None);
}

#[test]
fn model_companion_request_redirects_to_parent_mdl_entry() {
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Model Fixture")
            .entry("Models/Test/Thing.MDL", b"mdl bytes".to_vec())
            .entry("Models/Test/Thing.VVD", b"vvd bytes".to_vec())
            .build(),
    )
    .expect("fixture archive should load");
    let parent = archive
        .entry("Models/Test/Thing.MDL")
        .expect("parent model entry")
        .clone();
    let request = request_from_archive(archive, "Models/Test/Thing.VVD".to_owned(), 9, 123);

    let redirected = model_companion_preview_request(&request).expect("companion should redirect");

    assert_eq!(redirected.request_id, request.request_id);
    assert_eq!(redirected.entry_path, parent.path.as_str());
    assert_eq!(redirected.display_name, "Thing.MDL");
    assert_eq!(redirected.size_bytes, parent.size);
    assert_eq!(redirected.crc32, parent.crc32);
}

#[test]
fn model_companion_load_previews_the_parent_entry() {
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Model Fixture")
            .entry("Models/Test/Thing.MDL", b"mdl bytes".to_vec())
            .entry("Models/Test/Thing.VVD", b"vvd bytes".to_vec())
            .build(),
    )
    .expect("fixture archive should load");
    let request = request_from_archive(archive, "Models/Test/Thing.VVD".to_owned(), 9, 123);
    let data = load_preview_data(request, &test_tokens(), None)
        .expect("companion load should resolve through the parent");

    assert_eq!(data.entry_path, "Models/Test/Thing.MDL");
    assert_eq!(data.display_name, "Thing.MDL");
}

#[test]
fn model_companion_load_without_parent_reports_the_companion_itself() {
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Model Fixture")
            .entry("models/test/orphan.dx80.vtx", b"vtx bytes".to_vec())
            .build(),
    )
    .expect("fixture archive should load");
    let request = request_from_archive(archive, "models/test/orphan.dx80.vtx".to_owned(), 9, 123);
    let data = load_preview_data(request, &test_tokens(), None)
        .expect("orphaned companion should still produce an info preview");

    assert_eq!(data.entry_path, "models/test/orphan.dx80.vtx");
    assert!(matches!(
        data.content,
        PreviewContent::Info {
            reason: InfoReason::DecodeFailed,
            ..
        }
    ));
}

#[test]
fn model_companion_request_without_parent_is_not_redirected() {
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Model Fixture")
            .entry("models/test/missing_parent.dx80.vtx", b"vtx bytes".to_vec())
            .build(),
    )
    .expect("fixture archive should load");
    let request = request_from_archive(
        archive,
        "models/test/missing_parent.dx80.vtx".to_owned(),
        9,
        123,
    );

    assert!(model_companion_preview_request(&request).is_none());
}

#[test]
fn vtf_preview_links_to_same_stem_vmt_when_present() {
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Material Fixture")
            .entry("materials/test/thing.vtf", b"not a real vtf".to_vec())
            .entry(
                "materials/test/thing.vmt",
                br#""VertexlitGeneric" { "$basetexture" "test/thing" }"#.to_vec(),
            )
            .build(),
    )
    .expect("fixture archive should load");
    let request = request_from_archive(archive, "materials/test/thing.vtf".to_owned(), 14, 123);

    let target =
        related_preview_target(&request, b"not a real vtf").expect("vtf should link to vmt");

    assert_eq!(
        target,
        RelatedPreviewTarget {
            entry_path: "materials/test/thing.vmt".to_owned(),
            kind: RelatedPreviewKind::Material,
        }
    );
}

#[test]
fn vmt_preview_links_to_primary_basetexture_when_present() {
    let vmt_bytes = br#""VertexlitGeneric" { "$basetexture" "models/test/thing_color" }"#;
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Material Fixture")
            .entry("materials/models/test/thing.vmt", vmt_bytes.to_vec())
            .entry(
                "materials/models/test/thing_color.vtf",
                b"vtf bytes".to_vec(),
            )
            .build(),
    )
    .expect("fixture archive should load");
    let request = request_from_archive(
        archive,
        "materials/models/test/thing.vmt".to_owned(),
        vmt_bytes.len() as u64,
        123,
    );

    let data = preview_data_from_bytes(&request, vmt_bytes, &test_tokens(), None);

    assert_eq!(
        data.related_preview,
        Some(RelatedPreviewTarget {
            entry_path: "materials/models/test/thing_color.vtf".to_owned(),
            kind: RelatedPreviewKind::Texture,
        })
    );
}

#[test]
fn vmt_preview_without_resolved_basetexture_has_no_related_target() {
    let vmt_bytes = br#""VertexlitGeneric" { "$basetexture" "models/test/missing" }"#;
    let archive = PreviewArchive::from_gma(
        GmaFixtureBuilder::new("Material Fixture")
            .entry("materials/models/test/thing.vmt", vmt_bytes.to_vec())
            .build(),
    )
    .expect("fixture archive should load");
    let request = request_from_archive(
        archive,
        "materials/models/test/thing.vmt".to_owned(),
        vmt_bytes.len() as u64,
        123,
    );

    assert!(related_preview_target(&request, vmt_bytes).is_none());
}

#[test]
fn audio_preview_probes_tiny_wav_duration() {
    let bytes = tiny_wav_bytes();
    let request = request("sound/ui/tone.wav", &bytes);

    let data = preview_data_from_bytes(&request, &bytes, &test_tokens(), None);

    assert!(matches!(
        data.content,
        PreviewContent::Audio {
            duration_secs: Some(duration),
            ..
        } if (duration - 0.1).abs() < 0.01
    ));
}

#[test]
fn audio_decode_failure_becomes_info() {
    let bytes = b"not audio";
    let request = request("sound/broken.ogg", bytes);

    let data = preview_data_from_bytes(&request, bytes, &test_tokens(), None);

    assert!(matches!(
        data.content,
        PreviewContent::Info {
            reason: InfoReason::DecodeFailed
        }
    ));
}

#[test]
fn text_preview_truncates_large_line_sets() {
    let lines = (0..MAX_PREVIEW_LINES + 8)
        .map(|index| format!("print({index})"))
        .collect::<Vec<_>>()
        .join("\n");
    let request = request("lua/autorun/many.lua", lines.as_bytes());

    let data = preview_data_from_bytes(&request, lines.as_bytes(), &test_tokens(), None);

    assert!(matches!(
        data.content,
        PreviewContent::Code {
            ref lines,
            truncated: true,
        } if lines.len() == MAX_PREVIEW_LINES
    ));
}

#[test]
fn text_preview_over_hard_cap_becomes_too_large_info() {
    let bytes = vec![b'a'; TEXT_TOO_LARGE_BYTES + 1];
    let request = request("lua/autorun/huge.lua", &bytes);

    let data = preview_data_from_bytes(&request, &bytes, &test_tokens(), None);

    assert!(matches!(
        data.content,
        PreviewContent::Info {
            reason: InfoReason::TooLarge
        }
    ));

    let mut request = request;
    request.bypass_size_limits = true;
    let data = preview_data_from_bytes(&request, &bytes, &test_tokens(), None);
    assert!(matches!(
        data.content,
        PreviewContent::Code {
            truncated: true,
            ..
        }
    ));
}

#[test]
fn ttf_preview_renders_the_font_family() {
    let bytes = crate::assets::fonts::inter_regular_bytes();
    let request = request("resource/fonts/inter.ttf", bytes);

    let data = preview_data_from_bytes(&request, bytes, &test_tokens(), None);

    assert!(matches!(
        data.content,
        PreviewContent::Font {
            ref family,
            ..
        } if family == "Inter"
    ));
}

#[test]
fn invalid_ttf_becomes_decode_failed_info() {
    let bytes = b"not a font";
    let request = request("resource/fonts/broken.ttf", bytes);

    let data = preview_data_from_bytes(&request, bytes, &test_tokens(), None);

    assert!(matches!(
        data.content,
        PreviewContent::Info {
            reason: InfoReason::DecodeFailed
        }
    ));
}

#[test]
fn oversized_ttf_requires_load_anyway() {
    let bytes = vec![0; FONT_TOO_LARGE_BYTES + 1];
    let request = request("resource/fonts/huge.ttf", &bytes);

    let data = preview_data_from_bytes(&request, &bytes, &test_tokens(), None);

    assert!(matches!(
        data.content,
        PreviewContent::Info {
            reason: InfoReason::TooLarge
        }
    ));
}

fn tiny_wav_bytes() -> Vec<u8> {
    let channels = 1_u16;
    let sample_rate = 8_000_u32;
    let bits_per_sample = 16_u16;
    let sample_count = 800_u32;
    let block_align = channels * bits_per_sample / 8;
    let byte_rate = sample_rate * u32::from(block_align);
    let data_len = sample_count * u32::from(block_align);
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&byte_rate.to_le_bytes());
    bytes.extend_from_slice(&block_align.to_le_bytes());
    bytes.extend_from_slice(&bits_per_sample.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.resize(44 + data_len as usize, 0);
    bytes
}
