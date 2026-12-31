use super::{
    App, PublishedFileId, RootMessage, SearchFullRequest, SearchQuickRequest, Task, TaskHandle,
    TaskKind, flatten_blocking_ui_result, prepare_publish, preview_gma, run_search_full, search,
    send_root_message, spawn_blocking_detached_or_warn, steam_session, stream, workshop_url,
};
use crate::bridge::tasks::TransactionStatus;
use crate::bridge::ui_error::ResultExt as _;

use crate::generation::Generation;
use iced::widget::operation;

impl App {
    pub(super) fn refresh_quick_query(&mut self) -> Task<RootMessage> {
        let Some(query) = self.state.features.search.quick_query_for_refresh() else {
            return Task::none();
        };
        self.apply_search_message(search::Message::QueryEdited(query), self.update_context)
    }

    pub(super) fn search_focus_input_task(&self) -> Task<RootMessage> {
        operation::focus(search::SEARCH_INPUT_ID)
    }

    // Only the most recent debounce or slot waiter can submit work. Dropping
    // the receiver never frees a running worker's slot prematurely.
    pub(super) fn replace_quick_task(&mut self, task: Task<RootMessage>) -> Task<RootMessage> {
        let (task, handle) = task.abortable();
        self.quick_search_task = Some(handle.abort_on_drop());
        task
    }

    pub(super) fn search_quick_debounce_task(
        &self,
        request: SearchQuickRequest,
    ) -> Task<RootMessage> {
        Task::future(async move {
            tokio::time::sleep(search::QUICK_SEARCH_DEBOUNCE).await;
            request
        })
        .then(|request| {
            if request.cancelled() {
                Task::none()
            } else {
                Task::done(RootMessage::Search(search::Message::QuickDebounced(
                    request,
                )))
            }
        })
    }

    pub(super) fn search_quick_task(&self, request: SearchQuickRequest) -> Task<RootMessage> {
        let ctx = self.environment.ctx.clone();
        let worker = request.clone();
        Task::future(self.quick_search_slot.clone().lock_owned())
            .then(move |slot| {
                if worker.cancelled() {
                    return Task::none();
                }
                let worker = worker.clone();
                ctx.run_blocking("search-quick", move |app| {
                    let _slot = slot;
                    app.quick_search(&worker)
                })
            })
            .then(move |result| {
                if request.cancelled() {
                    return Task::none();
                }
                let result = match result.ui_err() {
                    Ok(Some(batch)) => Ok(batch),
                    Ok(None) => return Task::none(),
                    Err(error) => Err(error),
                };
                Task::done(RootMessage::Search(search::Message::QuickSearchCompleted(
                    request.key().clone(),
                    result,
                )))
            })
    }

    pub(super) fn search_metadata_task(
        &self,
        generation: Generation,
        item_ids: Vec<PublishedFileId>,
    ) -> Task<RootMessage> {
        let worker_item_ids = item_ids.clone();
        let delivery_item_ids = item_ids;
        self.environment
            .ctx
            .run_blocking("search-metadata", move |app| {
                let (metadata, stale_ids) = app.resolve_metadata(&worker_item_ids);
                search::resolve_metadata(&metadata, stale_ids)
            })
            .map(move |result| {
                RootMessage::Search(search::Message::MetadataCompleted(
                    generation,
                    delivery_item_ids.clone(),
                    result.ui_err(),
                ))
            })
    }

    pub(super) fn search_metadata_refresh_task(
        &mut self,
        generation: Generation,
        item_ids: Vec<PublishedFileId>,
    ) -> Task<RootMessage> {
        if let Some(task) =
            self.defer_steam_operation(steam_session::PendingRetry::SearchMetadataRefresh {
                generation,
                item_ids: item_ids.clone(),
            })
        {
            return task;
        }

        let worker_item_ids = item_ids.clone();
        let delivery_item_ids = item_ids;
        self.environment
            .ctx
            .run_blocking("search-metadata-refresh", move |app| {
                app.refresh_metadata(&worker_item_ids)
                    .map(|metadata| search::refresh_metadata(&metadata))
            })
            .map(move |result| {
                RootMessage::Search(search::Message::MetadataRefreshCompleted(
                    generation,
                    delivery_item_ids.clone(),
                    flatten_blocking_ui_result(result),
                ))
            })
    }

    pub(super) fn search_full_task(&mut self) -> Task<RootMessage> {
        let task = self
            .environment
            .ctx
            .create_task(TaskKind::Search, TransactionStatus::Searching);
        let Some(start) = self.state.features.search.begin_full_search(task.id()) else {
            task.error(gmpublished_backend::error_keys::CANCELLED);
            return Task::none();
        };

        if let Some(task_id) = start.cancel_task {
            let _cancelled = self.environment.ctx.cancel_task(task_id);
        }

        self.search_full_stream_task(start.request, task)
    }

    pub(super) fn search_full_stream_task(
        &self,
        request: SearchFullRequest,
        task: TaskHandle,
    ) -> Task<RootMessage> {
        let ctx = self.environment.ctx.clone();
        Task::stream(stream::channel(100, async move |output| {
            let fallback_request = request.clone();
            let mut schedule_error_output = output.clone();
            let worker_ctx = ctx.clone();
            let scheduled = spawn_blocking_detached_or_warn(
                &ctx,
                "search-full",
                "full-search worker",
                move |app| {
                    run_search_full(&worker_ctx, &app, request, task, output);
                },
            );
            if !scheduled {
                let _sent = send_root_message(
                    &mut schedule_error_output,
                    RootMessage::Search(search::Message::FullSearchFinished(fallback_request)),
                );
            }
        }))
    }

    pub(super) fn search_result_task(&mut self, row_id: usize) -> Task<RootMessage> {
        let Some(selection) = self.state.features.search.selection_for(row_id) else {
            log::debug!("ignored search activation for unknown row id `{row_id}`");
            return Task::none();
        };

        match selection.action {
            search::SelectionAction::InstalledAddon {
                path,
                workshop_id,
                preview_url,
            } => self.apply_preview_gma_message(
                preview_gma::Message::OpenRequested(
                    preview_gma::OpenTarget::new(path, selection.title, workshop_id).with_seed(
                        preview_gma::OpenSeed {
                            preview_url,
                            ..preview_gma::OpenSeed::default()
                        },
                    ),
                ),
                self.update_context,
            ),
            search::SelectionAction::MyWorkshop {
                workshop_id,
                title,
                tags,
                preview_url,
            } => {
                let (snapshot_request_id, snapshot_destination) =
                    self.prepare_publish_workshop_snapshot(workshop_id);
                self.prepare_publish_open_task(prepare_publish::OpenTarget::Update(
                    prepare_publish::UpdateTarget {
                        workshop_id,
                        title,
                        tags,
                        preview_url,
                        snapshot_request_id,
                        snapshot_destination,
                    },
                ))
            }
            search::SelectionAction::SteamWorkshop { workshop_id } => {
                self.open_url_task(workshop_url::workshop_item_url(workshop_id))
            }
            search::SelectionAction::InstalledAddonFile {
                addon_path,
                addon_title,
                workshop_id,
                entry_path,
            } => self.apply_preview_gma_message(
                preview_gma::Message::OpenRequested(
                    preview_gma::OpenTarget::new(addon_path, addon_title, workshop_id)
                        .with_initial_entry_preview(entry_path),
                ),
                self.update_context,
            ),
        }
    }
}
