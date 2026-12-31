mod effect;
mod message;
mod model;
mod state;
mod update;
mod view;

use iced::Subscription;

pub use effect::Effect;
pub use message::Message;
pub use model::PublishIconSubmitResult;
pub use model::{
    ContentPathVerificationRequest, IconVerificationRequest, IgnorePatternMutation,
    PublishIconSubmitRequestEnvelope, PublishSubmitContext, PublishSubmitRequestEnvelope,
    PublishSubmitResult, WorkshopContentRequest,
};
pub use state::{OpenTarget, State, UpdateTarget};
pub use update::{browser_rows_scrollable_id, update_at};
pub use view::view;

pub fn subscription(state: &State) -> Subscription<Message> {
    state
        .playback_subscription()
        .map(Message::IconAnimationTick)
}
