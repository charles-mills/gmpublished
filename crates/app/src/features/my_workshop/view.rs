use iced::Element;

use crate::assets;
use crate::i18n::{Arg, I18n, translated_error};
use crate::theme::ViewCtx;
use crate::widgets::addon_grid;
use crate::widgets::route_state::{self, Action, Glyph, RouteState, Tone};

use super::state::PageStatus;
use super::{Message, State};

pub const GRID_KEY: &str = "my-workshop-grid";

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    if state.is_loaded_and_empty() {
        return route_state::view(
            RouteState::new(
                Glyph::Icon(assets::icons::package_open()),
                Tone::Quiet,
                ctx.i18n.tr("my-workshop-empty-title"),
            )
            .action(Action::primary(
                ctx.i18n.tr("publish-new"),
                Message::Grid(addon_grid::Message::CardClicked(
                    super::model::PUBLISH_NEW_ROW_ID.into(),
                )),
            )),
            ctx,
        );
    }

    let status = status_line(state, ctx.i18n).or_else(|| partial_count_line(state, ctx.i18n));
    addon_grid::view(state.grid(), ctx.tokens, GRID_KEY, status).map(Message::Grid)
}

fn partial_count_line(state: &State, i18n: &I18n) -> Option<String> {
    let loaded = state.loaded_count();
    let total = state.total_count();
    if loaded == 0 || total == 0 || loaded >= total {
        return None;
    }

    Some(i18n.trn(
        "my-workshop-count",
        &[
            ("loaded", Arg::Number(&loaded.to_string())),
            ("total", Arg::Number(&total.to_string())),
        ],
    ))
}

fn status_line(state: &State, i18n: &I18n) -> Option<String> {
    match state.page_status() {
        PageStatus::Idle
        | PageStatus::Loaded
        | PageStatus::Complete
        | PageStatus::LoadingNextPage => None,
        PageStatus::LoadingFirstPage => Some(i18n.tr("my-workshop-loading")),
        PageStatus::Failed(error) => Some(i18n.trn(
            "my-workshop-error",
            &[("error", Arg::Text(translated_error(i18n, error).as_str()))],
        )),
    }
}
