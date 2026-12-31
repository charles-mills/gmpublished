use super::{Message, State};
use crate::widgets::forward::forward_widget_body;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse};
use std::time::Instant;

pub(super) fn track<'a>(
    grid: &'a State,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(Tracker {
        grid,
        content: content.into(),
    })
}

struct Tracker<'a> {
    grid: &'a State,
    content: Element<'a, Message>,
}

impl Widget<Message, Theme, Renderer> for Tracker<'_> {
    forward_widget_body!(content; tag, state, children, diff, size, size_hint, layout, operate, mouse_interaction, overlay, draw);

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if !shell.is_event_captured()
            && self
                .grid
                .track_pointer(cursor.position_in(layout.bounds()), Instant::now())
        {
            shell.publish(Message::PointerChanged);
        }
    }
}
