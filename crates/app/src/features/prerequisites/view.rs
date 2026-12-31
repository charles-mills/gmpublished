use iced::Element;

use crate::assets;
use crate::features::shell::Route;
use crate::theme::ViewCtx;
use crate::widgets::route_state::{self, Action as PanelAction, Glyph, RouteState, Tone};

use super::{Action, Blocker};

pub fn view<'a, M: Clone + 'a>(
    ctx: ViewCtx<'a>,
    route: Route,
    blocker: &Blocker,
    spinner_elapsed: f32,
    on_action: impl Fn(Action) -> M,
) -> Element<'a, M> {
    let i18n = ctx.i18n;
    let panel = match blocker {
        Blocker::SteamConnecting => RouteState::new(
            Glyph::Spinner(spinner_elapsed),
            Tone::Busy,
            i18n.tr("steam-connecting-title"),
        ),
        Blocker::SteamNotRunning { retrying } => {
            let retry = PanelAction::secondary(
                i18n.tr(if *retrying {
                    "steam-offline-checking"
                } else {
                    "steam-offline-retry"
                }),
                on_action(Action::RetrySteam),
            );
            let glyph = Glyph::Icon(assets::icons::cloud_off());
            let panel = if route == Route::Downloader {
                RouteState::new(glyph, Tone::Warn, i18n.tr("steam-offline-title-downloads"))
                    .body(i18n.tr("steam-offline-body-downloads"))
            } else {
                RouteState::new(glyph, Tone::Warn, i18n.tr("steam-offline-title"))
            };
            panel
                .action(PanelAction::primary(
                    i18n.tr("steam-offline-start"),
                    on_action(Action::StartSteam),
                ))
                .action(if *retrying { retry.disabled() } else { retry })
        }
        Blocker::SteamNotInstalled => RouteState::new(
            Glyph::Icon(assets::icons::cloud_off()),
            Tone::Warn,
            i18n.tr("steam-missing-title"),
        )
        .action(PanelAction::primary(
            i18n.tr("steam-missing-action"),
            on_action(Action::GetSteam),
        )),
        Blocker::GameSearching => RouteState::new(
            Glyph::Spinner(spinner_elapsed),
            Tone::Busy,
            i18n.tr("gmod-searching-title"),
        ),
        Blocker::GameMissing { can_install } => {
            let panel = RouteState::new(
                Glyph::Icon(assets::icons::folder_x()),
                Tone::Warn,
                i18n.tr("gmod-missing-title"),
            );
            // Without a live client `steam://install/4000` goes nowhere, so
            // locating an existing copy becomes the primary action instead.
            if *can_install {
                panel
                    .action(PanelAction::primary(
                        i18n.tr("gmod-missing-install"),
                        on_action(Action::InstallGame),
                    ))
                    .action(PanelAction::secondary(
                        i18n.tr("gmod-missing-locate"),
                        on_action(Action::LocateGame),
                    ))
            } else {
                panel.action(PanelAction::primary(
                    i18n.tr("gmod-missing-locate"),
                    on_action(Action::LocateGame),
                ))
            }
        }
        Blocker::GameBroken { path } => RouteState::new(
            Glyph::Icon(assets::icons::folder_x()),
            Tone::Warn,
            i18n.tr("gmod-broken-title"),
        )
        .body(i18n.tr("gmod-broken-body"))
        .detail(path.display().to_string())
        .action(PanelAction::primary(
            i18n.tr("gmod-missing-locate"),
            on_action(Action::LocateGame),
        ))
        .action(PanelAction::secondary(
            i18n.tr("gmod-broken-research"),
            on_action(Action::SearchGame),
        )),
    };

    route_state::view(panel, ctx)
}
