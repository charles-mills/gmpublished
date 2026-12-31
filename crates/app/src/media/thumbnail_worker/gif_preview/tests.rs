use super::*;
use gif::{Encoder, Frame, Repeat};

const TRANSPARENT: [u8; 4] = [0, 0, 0, 0];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

#[test]
fn decodes_three_generated_frames_with_dimensions_and_delays()
-> Result<(), Box<dyn std::error::Error>> {
    let bytes = gif_bytes(&[(RED, 30), (GREEN, 120), (BLUE, 250)])?;

    let frames = decode_gif_preview_frames(&bytes)?;

    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].width(), 6);
    assert_eq!(frames[0].height(), 4);
    assert_eq!(frames[1].width(), 6);
    assert_eq!(frames[1].height(), 4);
    assert_eq!(frames[2].width(), 6);
    assert_eq!(frames[2].height(), 4);
    assert_eq!(frames[0].delay(), Duration::from_millis(30));
    assert_eq!(frames[1].delay(), Duration::from_millis(120));
    assert_eq!(frames[2].delay(), Duration::from_millis(250));
    assert_eq!(decoded_byte_len(&frames), 6 * 4 * 4 * 3);
    Ok(())
}

#[test]
fn lazy_preview_holds_only_first_decoded_frame_initially() -> Result<(), Box<dyn std::error::Error>>
{
    let bytes = gif_bytes(&[(RED, 30), (GREEN, 120), (BLUE, 250)])?;

    let preview = decode_lazy_gif_preview(bytes, GIF_PREVIEW_MAX_EDGE)?;

    assert_eq!(preview.frame_count(), 3);
    assert_eq!(preview.initial_decoded_byte_len(), 6 * 4 * 4);
    assert_eq!(preview.initial_peak_decoded_byte_len(), 6 * 4 * 4);
    assert_eq!(
        gif_frame_delays(preview.encoded_bytes())?,
        vec![
            Duration::from_millis(30),
            Duration::from_millis(120),
            Duration::from_millis(250),
        ]
    );
    Ok(())
}

fn bake_gif_animation(bytes: &[u8], edge: u32) -> GifPreviewResult<Vec<GifPreviewFrame>> {
    playback_frames(bytes, edge, AnimationBudget::DETAIL, &Default::default())
}

#[test]
fn playback_keeps_individual_pixels_and_delays() -> Result<(), Box<dyn std::error::Error>> {
    let expected = [(RED, 30), (GREEN, 120), (BLUE, 250)];
    let frames = bake_gif_animation(&gif_bytes(&expected)?, GIF_PREVIEW_MAX_EDGE)?;
    assert_eq!(frames.len(), expected.len());
    for (frame, (color, delay)) in frames.iter().zip(expected) {
        assert_eq!((frame.width(), frame.height()), (6, 4));
        assert_eq!(frame.delay(), Duration::from_millis(delay.into()));
        assert!(rgba_pixels(frame).iter().all(|pixel| *pixel == color));
    }
    Ok(())
}

#[test]
fn bakes_steady_state_loop_fills_partial_first_frame() -> Result<(), Box<dyn std::error::Error>> {
    let f0 = indexed_frame(
        (0, 0),
        (3, 4),
        &[RED],
        &[0; 12],
        None,
        30,
        DisposalMethod::Keep,
    );
    let f1 = indexed_frame(
        (0, 0),
        (6, 4),
        &[GREEN],
        &[0; 24],
        None,
        30,
        DisposalMethod::Keep,
    );
    let bytes = indexed_gif_bytes(6, 4, &[f0, f1])?;

    let baked = bake_gif_animation(&bytes, GIF_PREVIEW_MAX_EDGE)?;

    assert_eq!(rgba_pixels(&baked[0])[0], RED);
    assert_eq!(rgba_pixels(&baked[0])[4], GREEN);
    Ok(())
}

#[test]
fn decimation_caps_the_frame_count_and_preserves_playback_time()
-> Result<(), Box<dyn std::error::Error>> {
    // Checks decimation output and relative playback time, independent of the
    // minimum-delay clamp. Does not measure how many frames are decoded.
    let clip = |count: usize| {
        (0..count)
            .map(|index| ([index as u8, 1, 2, 255], 4))
            .collect::<Vec<_>>()
    };

    let undecimated = bake_gif_animation(
        &gif_bytes(&clip(AnimationBudget::DETAIL.frames))?,
        GIF_PREVIEW_MAX_EDGE,
    )?;
    let decimated = bake_gif_animation(
        &gif_bytes(&clip(AnimationBudget::DETAIL.frames * 4))?,
        GIF_PREVIEW_MAX_EDGE,
    )?;

    assert_eq!(undecimated.len(), AnimationBudget::DETAIL.frames);
    assert_eq!(decimated.len(), AnimationBudget::DETAIL.frames);
    assert_eq!(
        decimated
            .iter()
            .map(GifPreviewFrame::delay)
            .sum::<Duration>(),
        undecimated
            .iter()
            .map(GifPreviewFrame::delay)
            .sum::<Duration>()
            * 4
    );
    assert!(decimated.iter().all(|frame| !frame.delay().is_zero()));
    Ok(())
}

#[test]
fn long_gif_bake_decimates_frames_and_merges_delays() -> Result<(), Box<dyn std::error::Error>> {
    let frames = (0..70)
        .map(|index| {
            (
                [index as u8, 0, 255_u8.saturating_sub(index as u8), 255],
                10,
            )
        })
        .collect::<Vec<_>>();
    let bytes = gif_bytes(&frames)?;

    let baked = bake_gif_animation(&bytes, GIF_PREVIEW_MAX_EDGE)?;

    assert_eq!(baked.len(), AnimationBudget::DETAIL.frames);
    assert_eq!(
        baked.iter().map(GifPreviewFrame::delay).sum::<Duration>(),
        Duration::from_millis(700)
    );
    assert!(baked.iter().all(|frame| !frame.delay().is_zero()));
    Ok(())
}

#[test]
fn frame_budget_bounds_pixels_without_softening_small_images() {
    for budget in [AnimationBudget::GRID, AnimationBudget::DETAIL] {
        for count in 1..=GIF_SOURCE_MAX_FRAMES {
            let edge = budget.edge(1536, count) as usize;
            assert!(edge * edge * 4 * count.min(budget.frames) <= budget.bytes);
            assert_eq!(budget.edge(256, count), 256);
        }
    }
}

#[test]
fn both_budgets_keep_loop_duration_when_resizing_and_skipping_frames()
-> Result<(), Box<dyn std::error::Error>> {
    let bytes = gif_bytes_with_size(700, 500, &[(BLUE, 20); 26])?;
    for budget in [AnimationBudget::GRID, AnimationBudget::DETAIL] {
        let frames = playback_frames(&bytes, 1024, budget, &Default::default())?;
        assert_eq!(frames.len(), 26.min(budget.frames));
        assert_eq!(frames[0].width(), budget.edge(1024, 26));
        assert!(decoded_byte_len(&frames) <= budget.bytes);
        assert_eq!(
            frames.iter().map(GifPreviewFrame::delay).sum::<Duration>(),
            Duration::from_millis(520)
        );
    }
    Ok(())
}

#[test]
fn large_gif_downscales_to_preview_edge_and_preserves_delays()
-> Result<(), Box<dyn std::error::Error>> {
    let bytes = gif_bytes_with_size(512, 384, &[(RED, 40), (BLUE, 120)])?;

    let frames = decode_gif_preview_frames(&bytes)?;

    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].width(), GIF_PREVIEW_MAX_EDGE);
    assert_eq!(frames[0].height(), 192);
    assert_eq!(frames[1].width(), GIF_PREVIEW_MAX_EDGE);
    assert_eq!(frames[1].height(), 192);
    assert_eq!(frames[0].delay(), Duration::from_millis(40));
    assert_eq!(frames[1].delay(), Duration::from_millis(120));
    assert_eq!(
        decoded_byte_len(&frames),
        GIF_PREVIEW_MAX_EDGE as usize * 192 * 4 * 2
    );
    Ok(())
}

#[test]
fn small_gif_is_not_upscaled() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = gif_bytes(&[([16, 32, 48, 255], 30)])?;

    let frames = decode_gif_preview_frames(&bytes)?;

    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].width(), 6);
    assert_eq!(frames[0].height(), 4);
    assert_eq!(decoded_byte_len(&frames), 6 * 4 * 4);
    Ok(())
}

#[test]
fn transparent_resize_uses_alpha_aware_resampling() -> Result<(), Box<dyn std::error::Error>> {
    let source_width = GIF_PREVIEW_MAX_EDGE * 2 + 1;
    let source_height = 16;
    let midpoint = source_width / 2;
    let mut rgba = Vec::with_capacity(
        crate::media::pixel::checked_rgba_len(source_width, source_height)
            .expect("test dimensions should fit in memory"),
    );
    for _y in 0..source_height {
        for x in 0..source_width {
            if x < midpoint {
                rgba.extend_from_slice(&[0, 255, 0, 0]);
            } else {
                rgba.extend_from_slice(&[240, 16, 8, 255]);
            }
        }
    }

    let mut decoder = GifFrameDecoder::new(GIF_PREVIEW_MAX_EDGE);
    let frame = decoder.frame_from_rgba(
        0,
        source_width,
        source_height,
        rgba,
        Duration::from_millis(30),
    )?;

    assert_eq!(frame.width(), GIF_PREVIEW_MAX_EDGE);
    let semitransparent_pixels = frame
        .rgba_bytes()
        .chunks_exact(4)
        .filter(|pixel| pixel[3] > 0 && pixel[3] < 255)
        .collect::<Vec<_>>();
    assert!(
        !semitransparent_pixels.is_empty(),
        "resize should create at least one antialiased edge pixel"
    );
    assert!(
        semitransparent_pixels
            .iter()
            .all(|pixel| pixel[0] >= 220 && pixel[1] <= 24 && pixel[2] <= 16),
        "transparent hidden green should not bleed into resized edge pixels"
    );
    Ok(())
}

#[test]
fn any_and_keep_disposal_preserve_composited_pixels() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = indexed_gif_bytes(
        3,
        1,
        &[
            indexed_frame((0, 0), (1, 1), &[RED], &[0], None, 10, DisposalMethod::Any),
            indexed_frame(
                (0, 0),
                (3, 1),
                &[TRANSPARENT, GREEN],
                &[0, 1, 0],
                Some(0),
                20,
                DisposalMethod::Keep,
            ),
            indexed_frame(
                (2, 0),
                (1, 1),
                &[BLUE],
                &[0],
                None,
                30,
                DisposalMethod::Keep,
            ),
        ],
    )?;

    let frames = decode_gif_preview_frames(&bytes)?;

    assert_eq!(rgba_pixels(&frames[0]), vec![RED, TRANSPARENT, TRANSPARENT]);
    assert_eq!(rgba_pixels(&frames[1]), vec![RED, GREEN, TRANSPARENT]);
    assert_eq!(rgba_pixels(&frames[2]), vec![RED, GREEN, BLUE]);
    Ok(())
}

#[test]
fn background_disposal_clears_frame_rect_after_presentation()
-> Result<(), Box<dyn std::error::Error>> {
    let bytes = indexed_gif_bytes(
        3,
        1,
        &[
            indexed_frame(
                (0, 0),
                (3, 1),
                &[RED],
                &[0, 0, 0],
                None,
                10,
                DisposalMethod::Keep,
            ),
            indexed_frame(
                (1, 0),
                (1, 1),
                &[GREEN],
                &[0],
                None,
                20,
                DisposalMethod::Background,
            ),
            indexed_frame(
                (2, 0),
                (1, 1),
                &[BLUE],
                &[0],
                None,
                30,
                DisposalMethod::Keep,
            ),
        ],
    )?;

    let frames = decode_gif_preview_frames(&bytes)?;

    assert_eq!(rgba_pixels(&frames[0]), vec![RED, RED, RED]);
    assert_eq!(rgba_pixels(&frames[1]), vec![RED, GREEN, RED]);
    assert_eq!(rgba_pixels(&frames[2]), vec![RED, TRANSPARENT, BLUE]);
    Ok(())
}

#[test]
fn previous_disposal_restores_canvas_before_next_frame() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = indexed_gif_bytes(
        3,
        1,
        &[
            indexed_frame(
                (0, 0),
                (3, 1),
                &[RED],
                &[0, 0, 0],
                None,
                10,
                DisposalMethod::Keep,
            ),
            indexed_frame(
                (1, 0),
                (1, 1),
                &[GREEN],
                &[0],
                None,
                20,
                DisposalMethod::Previous,
            ),
            indexed_frame(
                (2, 0),
                (1, 1),
                &[BLUE],
                &[0],
                None,
                30,
                DisposalMethod::Keep,
            ),
        ],
    )?;

    let frames = decode_gif_preview_frames(&bytes)?;

    assert_eq!(rgba_pixels(&frames[0]), vec![RED, RED, RED]);
    assert_eq!(rgba_pixels(&frames[1]), vec![RED, GREEN, RED]);
    assert_eq!(rgba_pixels(&frames[2]), vec![RED, RED, BLUE]);
    Ok(())
}

#[test]
fn invalid_bytes_return_typed_decode_error() {
    let error = decode_gif_preview_frames(b"not a gif")
        .expect_err("invalid bytes should produce a decode error");

    assert!(matches!(error, GifPreviewError::Decode(_)));
}

#[test]
fn oversized_logical_screen_is_rejected_by_decoder_limits() {
    let width = u16::try_from(GIF_DECODER_MAX_IMAGE_EDGE + 1)
        .expect("test limit should fit in GIF logical screen width");
    let bytes = gif_with_logical_screen_and_tiny_frame_bytes(width, 1);

    let error = decode_gif_preview_frames(&bytes)
        .expect_err("oversized logical screen should be rejected by limits");

    assert!(matches!(
        error,
        GifPreviewError::LogicalScreenTooLarge { .. }
    ));
}

#[test]
fn zero_delay_frame_clamps_to_minimum_delay() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = gif_bytes(&[([16, 32, 48, 255], 0)])?;
    let frames = decode_gif_preview_frames(&bytes)?;

    assert_eq!(frames[0].delay(), MIN_FRAME_DELAY);
    Ok(())
}

#[test]
fn public_frame_constructor_clamps_zero_delay() -> Result<(), Box<dyn std::error::Error>> {
    let frame = GifPreviewFrame::new(2, 2, vec![0; 2 * 2 * 4], Duration::ZERO)?;

    assert_eq!(frame.delay(), MIN_FRAME_DELAY);
    Ok(())
}

#[test]
fn huge_nanosecond_value_saturates() {
    assert_eq!(duration_from_nanos_saturating(u128::MAX), Duration::MAX);
}

#[test]
fn zero_denominator_delay_clamps_without_overflow() {
    assert_eq!(duration_from_ms_ratio(0, 0), MIN_FRAME_DELAY);
    assert_eq!(duration_from_ms_ratio(1, 0), MIN_FRAME_DELAY);
}

#[test]
fn tiny_delay_clamps_to_minimum_delay() {
    assert_eq!(duration_from_ms_ratio(1, 1), MIN_FRAME_DELAY);
    assert_eq!(duration_from_ms_ratio(1, 1_000), MIN_FRAME_DELAY);
}

fn gif_bytes(frames: &[([u8; 4], u32)]) -> GifPreviewResult<Vec<u8>> {
    gif_bytes_with_size(6, 4, frames)
}

fn gif_with_logical_screen_and_tiny_frame_bytes(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(35);
    bytes.extend_from_slice(b"GIF89a");
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[0x80, 0x00, 0x00]);
    bytes.extend_from_slice(&[0x00, 0x00, 0xff, 0xff, 0xff, 0xff]);
    bytes.extend_from_slice(&[
        0x2c, // Image descriptor.
        0x00, 0x00, // Left.
        0x00, 0x00, // Top.
        0x01, 0x00, // Width.
        0x01, 0x00, // Height.
        0x00, // No local color table.
        0x02, // LZW minimum code size.
        0x02, // Data block size.
        0x44, 0x01, // One-pixel image data.
        0x00, // Image data terminator.
    ]);
    bytes.push(0x3b);
    bytes
}

fn gif_bytes_with_size(
    width: u32,
    height: u32,
    frames: &[([u8; 4], u32)],
) -> GifPreviewResult<Vec<u8>> {
    let specs = frames
        .iter()
        .map(|(color, delay_ms)| {
            let width = u16::try_from(width).expect("test GIF width should fit u16");
            let height = u16::try_from(height).expect("test GIF height should fit u16");
            indexed_frame(
                (0, 0),
                (width, height),
                &[*color],
                &vec![0; usize::from(width) * usize::from(height)],
                None,
                *delay_ms,
                DisposalMethod::Keep,
            )
        })
        .collect::<Vec<_>>();
    let width = u16::try_from(width).expect("test GIF width should fit u16");
    let height = u16::try_from(height).expect("test GIF height should fit u16");
    indexed_gif_bytes(width, height, &specs)
}

struct IndexedGifFrame {
    left: u16,
    top: u16,
    width: u16,
    height: u16,
    palette: Vec<u8>,
    pixels: Vec<u8>,
    transparent: Option<u8>,
    delay_ms: u32,
    dispose: DisposalMethod,
}

fn indexed_frame(
    origin: (u16, u16),
    size: (u16, u16),
    colors: &[[u8; 4]],
    pixels: &[u8],
    transparent: Option<u8>,
    delay_ms: u32,
    dispose: DisposalMethod,
) -> IndexedGifFrame {
    let palette = colors
        .iter()
        .flat_map(|color| [color[0], color[1], color[2]])
        .collect::<Vec<_>>();
    IndexedGifFrame {
        left: origin.0,
        top: origin.1,
        width: size.0,
        height: size.1,
        palette,
        pixels: pixels.to_vec(),
        transparent,
        delay_ms,
        dispose,
    }
}

fn indexed_gif_bytes(
    width: u16,
    height: u16,
    frames: &[IndexedGifFrame],
) -> GifPreviewResult<Vec<u8>> {
    let mut bytes = Vec::new();
    {
        let mut encoder =
            Encoder::new(&mut bytes, width, height, &[]).map_err(GifPreviewError::Encode)?;
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(GifPreviewError::Encode)?;

        for spec in frames {
            let mut frame = Frame::from_palette_pixels(
                spec.width,
                spec.height,
                spec.pixels.clone(),
                spec.palette.clone(),
                spec.transparent,
            );
            frame.left = spec.left;
            frame.top = spec.top;
            frame.delay = gif_delay_cs(spec.delay_ms);
            frame.dispose = spec.dispose;
            encoder
                .write_frame(&frame)
                .map_err(GifPreviewError::Encode)?;
        }
    }
    Ok(bytes)
}

fn gif_delay_cs(delay_ms: u32) -> u16 {
    u16::try_from(delay_ms / 10).expect("test GIF delay should fit u16")
}

fn rgba_pixels(frame: &GifPreviewFrame) -> Vec<[u8; 4]> {
    frame
        .rgba_bytes()
        .chunks_exact(4)
        .map(|pixel| [pixel[0], pixel[1], pixel[2], pixel[3]])
        .collect()
}

#[test]
fn a_gif_with_more_source_frames_than_the_cap_is_refused_by_every_walk()
-> Result<(), Box<dyn std::error::Error>> {
    let under = vec![(RED, 10); GIF_SOURCE_MAX_FRAMES];
    let over = vec![(RED, 10); GIF_SOURCE_MAX_FRAMES + 1];

    let bytes = gif_bytes_with_size(1, 1, &under)?;
    assert_eq!(gif_frame_delays(&bytes)?.len(), GIF_SOURCE_MAX_FRAMES);
    assert_eq!(
        bake_gif_animation(&bytes, GIF_PREVIEW_MAX_EDGE)?.len(),
        AnimationBudget::DETAIL.frames
    );

    let bytes = gif_bytes_with_size(1, 1, &over)?;
    for error in [
        gif_frame_delays(&bytes).expect_err("the metadata walk carries its own cap"),
        bake_gif_animation(&bytes, GIF_PREVIEW_MAX_EDGE)
            .expect_err("the priming pass hits the cap before the bake pass does"),
        decode_lazy_gif_preview(bytes, GIF_PREVIEW_MAX_EDGE)
            .expect_err("preparing a lazy preview reads every delay"),
    ] {
        assert!(
            matches!(
                error,
                GifPreviewError::TooManyFrames {
                    limit: GIF_SOURCE_MAX_FRAMES
                }
            ),
            "expected a frame-count refusal, got {error}"
        );
    }
    Ok(())
}
