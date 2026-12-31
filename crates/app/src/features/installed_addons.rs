mod effect;
mod message;
mod model;
mod state;
mod update;
mod view;

use iced::Subscription;

pub use effect::Effect;
pub use message::Message;
pub use model::{
    ContextMenuRequest, PreviewTarget, metadata_patches, resolve_metadata, rows_from_snapshot,
};
pub use state::State;
pub use update::update;
pub use view::{GRID_KEY, view};

pub fn subscription(state: &State) -> Subscription<Message> {
    if state.needs_card_motion_ticks() {
        crate::theme::motion::redraw_subscription(true).map(Message::AnimationTick)
    } else if state.has_active_animations() {
        crate::theme::motion::gif_redraw_subscription().map(Message::AnimationTick)
    } else {
        Subscription::none()
    }
}

#[cfg(test)]
pub fn profile_grid(count: usize, autoplay: bool) -> State {
    use crate::bridge::{domain::PublishedFileId, library::LibraryRefreshReason};
    let mut state = State::default();
    state.set_play_gifs_by_default(autoplay);
    state.enter_route();
    let rows = (0..count)
        .map(|index| {
            let id = PublishedFileId::fixture(index as u64 + 1);
            let mut row = model::Row::for_test(&index.to_string(), "Fixture", Some(id));
            row.apply_metadata_patch(&model::MetadataPatch::for_test(
                id,
                "Fixture",
                Some(&format!("https://example.invalid/{index}")),
            ));
            row
        })
        .collect();
    state.apply_snapshot(LibraryRefreshReason::Startup, Ok(rows));
    state
}
