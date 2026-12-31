//! Offline performance fixture. Run in a fresh process for each sample.
use super::*;
use crate::features::installed_addons::{self, Message as GridMessage};
use crate::media::thumbnail_worker::write_source_bytes;
use crate::widgets::{addon_grid, grid_rows::CardId};
use std::time::Instant;

fn fixture_gif() -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut writer =
            gif::Encoder::new(&mut bytes, 256, 256, &[10, 20, 30, 180, 90, 60]).unwrap();
        for step in 0..40 {
            let pixels = (0..256 * 256)
                .map(|p| (((p % 256 + step * 5) / 18 + p / 4096) % 2) as u8)
                .collect::<Vec<_>>();
            let mut frame = gif::Frame::from_indexed_pixels(256, 256, pixels, None);
            frame.delay = 5;
            writer.write_frame(&frame).unwrap();
        }
    }
    bytes
}

#[test]
#[ignore = "explicit performance run"]
fn scroll_profile() {
    let scenario = std::env::var("THUMB_SCENARIO").unwrap_or_else(|_| "hover".to_owned());
    let autoplay = matches!(scenario.as_str(), "auto" | "gpu");
    let count = 120;
    let mut grid = installed_addons::profile_grid(count, autoplay);
    let dir = tempfile::tempdir().unwrap();
    let mut manager = Manager::new(Config {
        disk_cache_dir: Some(dir.path().to_owned()),
        ..Config::default()
    });
    let gif = fixture_gif();
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(384, 384, |x, y| {
        image::Rgba([x as u8, y as u8, 42, 255])
    }))
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    for index in 0..count {
        let source = if index % 3 == 0 && scenario != "stills" {
            &gif
        } else {
            png.get_ref()
        };
        write_source_bytes(
            manager.disk_cache.as_ref().unwrap(),
            &format!("https://example.invalid/{index}"),
            source,
        );
    }
    let mut jobs = 0;
    let mut frames = 0;
    let mut peak_cache = 0;
    let mut seen = HashSet::new();
    let start = Instant::now();
    let mut first_ms = 0.;
    let mut hover_ms = 0.;
    for step in 0..=40 {
        let offset = step.min(40 - step) * 240;
        let message = if step == 0 {
            addon_grid::Message::ViewportResized(960, 600)
        } else {
            addon_grid::Message::Scrolled(offset)
        };
        let _ = installed_addons::update(&mut grid, GridMessage::Grid(message));
        let visible = grid.grid().visible_item_range();
        assert!(!visible.is_empty());
        seen.extend(visible.clone());
        for hover in [false, true] {
            if hover && (step != 0 || scenario != "hover") {
                continue;
            }
            let t = Instant::now();
            if hover {
                let _ = installed_addons::update(
                    &mut grid,
                    GridMessage::Grid(addon_grid::Message::CardHoverChanged(
                        CardId::from("0"),
                        true,
                    )),
                );
            }
            grid.release_offscreen_thumbnails();
            let mut deliveries = manager.apply_demands(grid.thumbnail_demands());
            while let Some(job) = manager.next_candidate_for_test() {
                jobs += 1;
                let result = run_prepared_thumbnail_request(
                    manager.disk_cache.as_ref(),
                    &job.request,
                    FetchProfile::Interactive,
                    &job.cancellation,
                )
                .unwrap();
                if let ThumbnailWorkerOutcome::Completed(prepared) = &result {
                    frames += prepared.animation().map_or(0, |a| a.frames().len());
                }
                deliveries.extend(
                    manager
                        .complete_job(job.request.key(), job.job_id, job.attempt, Ok(result))
                        .messages,
                );
            }
            for message in deliveries {
                if let Message::Delivered(delivery) = message {
                    assert!(grid.apply_thumbnail_delivery(&delivery));
                }
            }
            for i in visible.clone() {
                assert!(
                    grid.drag_thumbnail_for_card(&CardId::from(i.to_string()))
                        .is_some()
                );
            }
            if scenario == "gpu" {
                assert!(grid.has_active_animations());
                profile_playback(&mut grid);
                return;
            }
            peak_cache = peak_cache.max(manager.cache.weight());
            if step == 0 {
                if hover {
                    hover_ms = t.elapsed().as_secs_f64() * 1000.;
                    assert!(grid.has_active_animations());
                    let _ = installed_addons::update(
                        &mut grid,
                        GridMessage::Grid(addon_grid::Message::CardHoverChanged(
                            CardId::from("0"),
                            false,
                        )),
                    );
                } else {
                    first_ms = start.elapsed().as_secs_f64() * 1000.;
                    assert_eq!(grid.has_active_animations(), autoplay);
                }
            }
        }
    }
    println!(
        "PROFILE {}",
        serde_json::json!({"case":scenario,"jobs":jobs,"frames":frames,"seen":seen.len(),"first_ms":first_ms,"hover_ms":hover_ms,"cache_bytes":peak_cache,"scroll_ms":start.elapsed().as_secs_f64()*1000.})
    );
}

// Render one two-second loop through Iced's real image atlas. Every sample
// uses the same synthetic clock and reads back all 125 frames.
fn profile_playback(grid: &mut installed_addons::State) {
    use iced_test::core::renderer::Headless as _;
    use iced_test::runtime::{UserInterface, user_interface};
    let mut renderer = futures::executor::block_on(iced::Renderer::new(
        crate::assets::fonts::default_font(),
        iced::Pixels(16.0),
        Some("wgpu"),
    ))
    .expect("wgpu renderer");
    let tokens = crate::theme::Tokens::dark();
    let mut cache = user_interface::Cache::default();
    let mut last = Vec::new();
    let mut changes = 0;
    let start = Instant::now();
    for tick in 0..125 {
        let now = start + std::time::Duration::from_millis(tick * 16);
        let _ = installed_addons::update(grid, GridMessage::AnimationTick(now));
        let mut ui = UserInterface::build(
            addon_grid::view(grid.grid(), &tokens, installed_addons::GRID_KEY, None),
            iced::Size::new(960., 600.),
            cache,
            &mut renderer,
        );
        let cursor = iced::mouse::Cursor::Unavailable;
        let _ = ui.update(
            &[iced::Event::Window(iced::window::Event::RedrawRequested(
                now,
            ))],
            cursor,
            &mut renderer,
            &mut iced_test::core::clipboard::Null,
            &mut Vec::new(),
        );
        ui.draw(
            &mut renderer,
            &iced::Theme::Dark,
            &iced::advanced::renderer::Style {
                text_color: iced::Color::WHITE,
            },
            cursor,
        );
        cache = ui.into_cache();
        let pixels = renderer.screenshot(iced::Size::new(960, 600), 1., iced::Color::BLACK);
        if pixels != last {
            changes += 1;
        }
        last = pixels;
    }
    assert!(changes > 1, "expected animated pixels");
    println!(
        "PROFILE {}",
        serde_json::json!({"case":"gpu","seen":grid.grid().visible_item_range().len(),"changes":changes,"render_ms":start.elapsed().as_secs_f64()*1000.})
    );
}

#[test]
fn poster_upgrades_on_hover_and_late_playback_cannot_replace_it() {
    use installed_addons::Effect::ThumbnailDemandsChanged;
    let mut grid = installed_addons::profile_grid(1, false);
    let dir = tempfile::tempdir().unwrap();
    let mut manager = Manager::new(Config {
        disk_cache_dir: Some(dir.path().to_owned()),
        ..Config::default()
    });
    write_source_bytes(
        manager.disk_cache.as_ref().unwrap(),
        "https://example.invalid/0",
        &fixture_gif(),
    );
    let _ = installed_addons::update(
        &mut grid,
        GridMessage::Grid(addon_grid::Message::ViewportResized(960, 600)),
    );
    let hover = |grid: &mut installed_addons::State, active| {
        let effects = installed_addons::update(
            grid,
            GridMessage::Grid(addon_grid::Message::CardHoverChanged(
                CardId::from("0"),
                active,
            )),
        );
        assert!(effects.contains(&ThumbnailDemandsChanged));
        grid.release_offscreen_thumbnails();
    };
    let decode = |manager: &mut Manager, grid: &installed_addons::State, mode| {
        assert!(manager.apply_demands(grid.thumbnail_demands()).is_empty());
        let job = manager.next_candidate_for_test().unwrap();
        assert_eq!(job.request.key().mode(), mode);
        let result = run_prepared_thumbnail_request(
            manager.disk_cache.as_ref(),
            &job.request,
            FetchProfile::Interactive,
            &job.cancellation,
        )
        .unwrap();
        let mut messages = manager
            .complete_job(job.request.key(), job.job_id, job.attempt, Ok(result))
            .messages;
        let Message::Delivered(ready) = messages.pop().unwrap() else {
            panic!("expected delivery")
        };
        ready
    };
    let poster = decode(&mut manager, &grid, ThumbnailMode::Poster);
    let DeliveryResult::Ready(still) = &poster.result else {
        panic!("expected poster")
    };
    assert!(still.deferred && still.animation().is_none());
    assert!(grid.apply_thumbnail_delivery(&poster));
    assert!(grid.thumbnail_demands().demands.is_empty());
    hover(&mut grid, true);
    let playback = decode(&mut manager, &grid, ThumbnailMode::GridPlayback);
    hover(&mut grid, false);
    assert!(!grid.apply_thumbnail_delivery(&playback));
    assert!(!grid.has_active_animations());
    hover(&mut grid, true);
    let mut cached = manager.apply_demands(grid.thumbnail_demands());
    let Message::Delivered(delivery) = cached.pop().unwrap() else {
        panic!("expected memory hit")
    };
    assert!(grid.apply_thumbnail_delivery(&delivery));
    assert!(grid.has_active_animations());
    assert!(!grid.apply_thumbnail_delivery(&poster));
    hover(&mut grid, false);
    assert!(!grid.has_active_animations());
    assert!(grid.drag_thumbnail_for_card(&CardId::from("0")).is_some());
    grid.set_play_gifs_by_default(true);
    assert_eq!(grid.thumbnail_demands().demands.len(), 1);
    grid.set_window_focused(false);
    assert!(grid.thumbnail_demands().demands.is_empty());
}

#[test]
fn only_visible_cards_request_playback_even_with_autoplay() {
    let mut grid = installed_addons::profile_grid(100, true);
    let _ = installed_addons::update(
        &mut grid,
        GridMessage::Grid(addon_grid::Message::ViewportResized(960, 600)),
    );
    let visible = grid.grid().visible_item_range();
    let set = grid.thumbnail_demands();
    assert!(set.demands.len() > visible.len());
    for demand in set.demands {
        let index = demand.id.row_key().unwrap().parse::<usize>().unwrap();
        let expected = if visible.contains(&index) {
            ThumbnailMode::GridPlayback
        } else {
            ThumbnailMode::Poster
        };
        assert_eq!(demand.capabilities.mode(), expected);
    }
}
