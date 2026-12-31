use super::{App, RootMessage, Task, search, thumbnail_demand};
use crate::bridge::library::LibrarySnapshot;
use crate::generation::Generation;

/// Must match the grids' 256px demand so warming fills the keys they read.
const WARM_THUMBNAIL_MAX_EDGE: u32 = 256;

impl App {
    pub(super) fn thumbnail_scale_changed_task(&mut self) -> Task<RootMessage> {
        self.state.invalidate_ready_thumbnails();
        let viewport_height = self.search_dropdown_list_viewport_height();
        let demand_sets = self.state.thumbnail_demand_sets(viewport_height);

        self.environment
            .thumbnails
            .set_demand_sets(&self.environment.ctx, demand_sets)
            .map(RootMessage::ThumbnailDemand)
    }

    pub(super) fn grid_thumbnail_demands(&mut self) -> Task<RootMessage> {
        Task::batch([
            self.my_workshop_thumbnail_demands(),
            self.installed_addons_thumbnail_demands(),
        ])
    }

    pub(super) fn my_workshop_thumbnail_demands(&mut self) -> Task<RootMessage> {
        let _released = self
            .state
            .features
            .my_workshop
            .release_offscreen_thumbnails();

        self.environment
            .thumbnails
            .set_demands(
                &self.environment.ctx,
                self.state.features.my_workshop.thumbnail_demands(),
            )
            .map(RootMessage::ThumbnailDemand)
    }

    pub(super) fn prepare_publish_thumbnail_demands(&mut self) -> Task<RootMessage> {
        self.environment
            .thumbnails
            .set_demands(
                &self.environment.ctx,
                self.state.features.prepare_publish.thumbnail_demands(),
            )
            .map(RootMessage::ThumbnailDemand)
    }

    pub(super) fn search_thumbnail_demands(&mut self) -> Task<RootMessage> {
        let viewport_height = self.search_dropdown_list_viewport_height();
        let metadata_task = self.search_thumbnail_metadata_task(viewport_height);
        let demands = self
            .state
            .features
            .search
            .thumbnail_demands(viewport_height);
        let thumbnail_task = self
            .environment
            .thumbnails
            .set_demands(&self.environment.ctx, demands)
            .map(RootMessage::ThumbnailDemand);
        Task::batch([metadata_task, thumbnail_task])
    }

    pub(super) fn description_editor_thumbnail_demands(&mut self) -> Task<RootMessage> {
        self.environment
            .thumbnails
            .set_demands(
                &self.environment.ctx,
                self.state.features.description_editor.thumbnail_demands(),
            )
            .map(RootMessage::ThumbnailDemand)
    }

    pub(super) fn preview_gma_thumbnail_demands(&mut self) -> Task<RootMessage> {
        self.environment
            .thumbnails
            .set_demands(
                &self.environment.ctx,
                self.state.features.preview_gma.thumbnail_demands(),
            )
            .map(RootMessage::ThumbnailDemand)
    }

    fn search_thumbnail_metadata_task(&mut self, viewport_height: f32) -> Task<RootMessage> {
        let Some((generation, item_ids)) = self
            .state
            .features
            .search
            .take_thumbnail_metadata_request(viewport_height)
        else {
            return Task::none();
        };

        self.search_metadata_task(generation, item_ids)
    }

    fn search_dropdown_list_viewport_height(&self) -> f32 {
        search::dropdown_list_viewport_height(
            &self.state.features.search,
            self.state.viewport_size,
            &self.state.tokens,
        )
    }

    pub(super) fn installed_addons_thumbnail_demands(&mut self) -> Task<RootMessage> {
        let _released = self
            .state
            .features
            .installed_addons
            .release_offscreen_thumbnails();

        self.environment
            .thumbnails
            .set_demands(
                &self.environment.ctx,
                self.state.features.installed_addons.thumbnail_demands(),
            )
            .map(RootMessage::ThumbnailDemand)
    }

    // Speculate only on the first few cards. Never walk the whole library to
    // fill the disk cache, and let an open grid schedule its own requests.
    pub(super) fn warm_library_kick_task(
        &mut self,
        snapshot: &LibrarySnapshot,
    ) -> Task<RootMessage> {
        if self.library_warm_kicked || snapshot.addons.is_empty() {
            return Task::none();
        }
        self.library_warm_kicked = true;
        self.environment
            .thumbnails
            .scale_disk_cache_to_library(snapshot.addons.len());

        if self.state.features.installed_addons.is_route_visible() {
            return Task::none();
        }
        let ids = snapshot
            .addons
            .iter()
            .take(8)
            .filter_map(|addon| addon.workshop_id)
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Task::none();
        }
        // Prime and filter the disk index off-thread: its first access scans the
        // cache directory. `apply_demands` checks again for sources banked between
        // this filter and demand application.
        let disk_cache = self.environment.thumbnails.disk_cache_handle();
        self.environment
            .ctx
            .run_blocking("warm-library-preview-urls", move |app| {
                if let Some(cache) = &disk_cache {
                    cache.prime_index();
                }
                let (cached, _stale) = app.resolve_metadata(&ids);
                cached
                    .into_iter()
                    .filter_map(|metadata| {
                        metadata
                            .preview_url
                            .map(|preview_url| (metadata.id, preview_url))
                    })
                    .filter(|(_, preview_url)| {
                        !disk_cache
                            .as_ref()
                            .is_some_and(|cache| cache.contains_source(preview_url))
                    })
                    .collect::<Vec<_>>()
            })
            .map(|result| match result {
                Ok(preview_urls) => RootMessage::WarmLibraryResolved(preview_urls),
                Err(error) => {
                    log::debug!("library warm preview-URL resolve failed: {error}");
                    RootMessage::WarmLibraryResolved(Vec::new())
                }
            })
    }

    pub(super) fn warm_library_demands_task(
        &mut self,
        preview_urls: Vec<(crate::bridge::domain::PublishedFileId, String)>,
    ) -> Task<RootMessage> {
        if preview_urls.is_empty() || self.state.features.installed_addons.is_route_visible() {
            return Task::none();
        }
        let demands = preview_urls
            .into_iter()
            .filter(|(_, url)| !url.is_empty())
            .map(|(id, url)| thumbnail_demand::Demand {
                id: thumbnail_demand::DemandId::workshop(id),
                input: crate::media::thumbnail_worker::ThumbnailInput::from_url(url),
                logical_max_edge: WARM_THUMBNAIL_MAX_EDGE,
                priority: thumbnail_demand::Priority::Prefetch,
                capabilities: thumbnail_demand::DemandCapabilities::CACHE_ONLY,
            })
            .collect();
        let set = thumbnail_demand::DemandSet {
            owner: thumbnail_demand::Owner::WarmLibrary,
            generation: Generation::INITIAL,
            replace: thumbnail_demand::ReplaceMode::Owner,
            demands,
        };
        self.environment
            .thumbnails
            .set_demands(&self.environment.ctx, set)
            .map(RootMessage::ThumbnailDemand)
    }

    pub(super) fn size_analyzer_thumbnail_demands(&mut self) -> Task<RootMessage> {
        self.environment
            .thumbnails
            .set_demands(
                &self.environment.ctx,
                self.state.features.size_analyzer.thumbnail_demands(),
            )
            .map(RootMessage::ThumbnailDemand)
    }
}

pub(super) fn log_thumbnail_delivery(delivery: &thumbnail_demand::Delivery) {
    match &delivery.result {
        thumbnail_demand::DeliveryResult::Ready(ready) => {
            let metadata = ready.metadata();
            let _handle_id = ready.handle().id();
            log::debug!(
                "thumbnail ready for {:?} generation {} id {} key {:?} (ready key {:?}, {}x{})",
                delivery.owner,
                delivery.generation,
                delivery.id,
                delivery.key,
                ready.key(),
                metadata.width,
                metadata.height
            );
        }
        thumbnail_demand::DeliveryResult::Placeholder(_) => {}
        thumbnail_demand::DeliveryResult::Failed { error } => {
            log::debug!(
                "thumbnail failed for {:?} generation {} id {} key {:?}: {error}",
                delivery.owner,
                delivery.generation,
                delivery.id,
                delivery.key
            );
        }
    }
}
