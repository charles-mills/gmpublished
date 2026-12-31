use iced::Element;

use crate::assets;
use crate::i18n::{Arg, I18n, translated_error};
use crate::theme::ViewCtx;
use crate::widgets::addon_grid;
use crate::widgets::route_state::{self, Glyph, RouteState, Tone};

use super::state::Library;
use super::{Message, State};

pub const GRID_KEY: &str = "installed-addons-grid";

pub fn view<'a>(state: &'a State, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    if matches!(state.library(), Library::Scanned(rows) if rows.is_empty()) {
        return route_state::view(
            RouteState::new(
                Glyph::Icon(assets::icons::package_open()),
                Tone::Quiet,
                ctx.i18n.tr("installed-addons-empty-title"),
            ),
            ctx,
        );
    }

    let status = status_line(state, ctx.i18n);
    addon_grid::view(state.grid(), ctx.tokens, GRID_KEY, status).map(Message::Grid)
}

fn status_line(state: &State, i18n: &I18n) -> Option<String> {
    match state.library() {
        Library::Unscanned | Library::Scanned(_) => None,
        Library::Scanning => Some(i18n.tr("installed-addons-loading")),
        Library::Failed(error) => Some(i18n.trn(
            "installed-addons-error",
            &[("error", Arg::Text(translated_error(i18n, error).as_str()))],
        )),
    }
}
