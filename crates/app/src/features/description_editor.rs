mod effect;
mod markup;
mod message;
mod state;
mod update;
mod view;

pub use effect::{Effect, SaveRequest, SourceRequest};
use iced::Subscription;
pub use message::{FetchedSource, Message, SaveOutcome};
pub use state::State;
pub use update::update_at;
pub use view::view;

/// Tick only while the editor is open, focused, and playing an animation.
pub fn subscription(state: &State) -> Subscription<Message> {
    state
        .playback_subscription()
        .map(|_| Message::AnimationTick)
}
