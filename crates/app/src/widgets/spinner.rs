use std::time::{Duration, Instant};

use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, mouse};

use crate::theme::{self, Tokens};

const KEYFRAMES: [f32; 11] = [
    120.0, 110.0, 100.0, 90.0, 80.0, 70.0, 60.0, 50.0, 40.0, 140.0, 120.0,
];
const FULL_HEIGHT: f32 = 140.0;
const OFFSETS: [f32; 5] = [0.5, 0.25, 0.0, 0.25, 0.5];
const INTERVAL: Duration = Duration::from_millis(33);

pub fn spinner<'a, M: 'a>(tokens: &Tokens, size: f32) -> Element<'a, M> {
    Element::new(Spinner {
        size,
        animated: tokens.motion.enabled(),
        style: theme::styles::spinner_bar(tokens),
    })
}

// All five bars fit in a fixed box. Sampling the phase on a native redraw
// keeps animation out of the application message and layout paths.
struct Spinner {
    size: f32,
    animated: bool,
    style: iced::widget::container::Style,
}

struct Phase {
    start: Instant,
    current: f32,
}

impl<M> Widget<M, Theme, Renderer> for Spinner {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Phase>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Phase {
            start: Instant::now(),
            current: 0.0,
        })
    }
    fn size(&self) -> Size<Length> {
        Size::new(
            Length::Fixed((self.size * 15.0 / FULL_HEIGHT).max(2.0) * 9.0),
            Length::Fixed(self.size),
        )
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = <Self as Widget<M, Theme, Renderer>>::size(self);
        layout::Node::new(limits.resolve(size.width, size.height, Size::ZERO))
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event
            && self.animated
            && viewport.intersection(&layout.bounds()).is_some()
        {
            let phase = tree.state.downcast_mut::<Phase>();
            phase.current = now.saturating_duration_since(phase.start).as_secs_f32();
            shell.request_redraw_at(*now + INTERVAL);
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        if viewport.intersection(&b).is_none() {
            return;
        }
        let elapsed = if self.animated {
            tree.state.downcast_ref::<Phase>().current
        } else {
            0.0
        };
        let width = b.width / 9.0;
        for (i, offset) in OFFSETS.into_iter().enumerate() {
            let phase = (elapsed + offset).rem_euclid(1.0) * (KEYFRAMES.len() - 1) as f32;
            let index = (phase as usize).min(KEYFRAMES.len() - 2);
            let fraction = phase - index as f32;
            let keyed = KEYFRAMES[index] + (KEYFRAMES[index + 1] - KEYFRAMES[index]) * fraction;
            let height = (keyed / FULL_HEIGHT * b.height).max(1.0);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: b.x + 2.0 * i as f32 * width,
                        y: b.center_y() - height * 0.5,
                        width,
                        height,
                    },
                    border: self.style.border,
                    ..Default::default()
                },
                self.style
                    .background
                    .unwrap_or_else(|| iced::Color::TRANSPARENT.into()),
            );
        }
    }
}
