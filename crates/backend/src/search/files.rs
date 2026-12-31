//! File queries borrow the library's immutable entry slices. Only the final
//! winners leave this module as owned SearchItems.
use super::{
    FileSearchAddon, Pattern, QuickSearchHit, QuickSearchResult, SearchItem, Transaction, score,
};
use rayon::prelude::*;
use std::{cmp::Ordering, collections::BinaryHeap, sync::Arc};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileSearchEntry {
    pub path: String,
    pub size: u64,
    pub crc32: u32,
}

#[derive(Clone, Debug)]
pub struct FileSearchSegment {
    pub addon: Arc<FileSearchAddon>,
    pub entries: Arc<[FileSearchEntry]>,
    pub timestamp: u64,
}

// Ascending order is best first, just like quick_hit_order. The ordinal
// breaks exact ties within a snapshot, including duplicate archive paths.
struct Candidate<'a> {
    segment: &'a FileSearchSegment,
    entry: &'a FileSearchEntry,
    score: u32,
    len: usize,
    ordinal: usize,
}

impl Ord for Candidate<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .score
            .cmp(&self.score)
            .then_with(|| other.segment.timestamp.cmp(&self.segment.timestamp))
            .then_with(|| other.len.cmp(&self.len))
            .then_with(|| self.segment.addon.path.cmp(&other.segment.addon.path))
            .then_with(|| self.entry.path.cmp(&other.entry.path))
            .then_with(|| self.ordinal.cmp(&other.ordinal))
    }
}
impl PartialOrd for Candidate<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Candidate<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Candidate<'_> {}

impl Candidate<'_> {
    fn into_hit(self) -> QuickSearchHit {
        QuickSearchHit {
            score: self.score,
            item: Arc::new(SearchItem::new_installed_addon_file(
                Arc::clone(&self.segment.addon),
                self.entry.path.clone(),
                self.entry.size,
                self.entry.crc32,
                self.segment.timestamp,
            )),
        }
    }
}

#[derive(Default)]
struct Selection<'a> {
    hits: BinaryHeap<Candidate<'a>>,
    matches: usize,
}

impl<'a> Selection<'a> {
    fn retain(&mut self, hit: Candidate<'a>, limit: usize) {
        if self.hits.len() < limit {
            self.hits.push(hit);
        } else if let Some(mut worst) = self.hits.peek_mut()
            && hit < *worst
        {
            *worst = hit;
        }
    }
}

pub(super) fn search(
    segments: &[FileSearchSegment],
    pattern: &Pattern,
    limit: usize,
    transaction: Option<&Transaction>,
    cancelled: &(impl Fn() -> bool + Sync),
) -> Option<QuickSearchResult> {
    const CHUNK: usize = 1024;
    let mut chunks = Vec::new();
    let mut count = 0;
    for segment in segments {
        if cancelled() {
            return None;
        }
        let addon = &segment.addon;
        let common = score(pattern, &addon.title)
            .max(addon.id_str.as_deref().and_then(|id| score(pattern, id)));
        let len = addon
            .title
            .len()
            .max(addon.id_str.as_deref().map_or(0, str::len));
        for entries in segment.entries.chunks(CHUNK) {
            chunks.push((segment, entries, count, common, len));
            count += entries.len();
        }
    }

    // Bound scratch to one heap per lane even on a single very large archive.
    let lanes = rayon::current_num_threads().min(chunks.len());
    let completed = parking_lot::Mutex::new(0_usize);
    let selected = (0..lanes)
        .into_par_iter()
        .map(|lane| {
            let mut selected = Selection::default();
            for &(segment, entries, offset, common, len) in chunks.iter().skip(lane).step_by(lanes)
            {
                if cancelled() {
                    return None;
                }
                for (i, entry) in entries.iter().enumerate() {
                    let path = entry.path.as_str();
                    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
                    if let Some(rank) = common.max(score(pattern, name)).max(score(pattern, path)) {
                        selected.matches += 1;
                        selected.retain(
                            Candidate {
                                score: rank,
                                len: len.max(path.len()),
                                segment,
                                entry,
                                ordinal: offset + i,
                            },
                            limit,
                        );
                    }
                }
                if let Some(tx) = transaction {
                    // Serialize just the chunk counter and notification, never scoring.
                    let mut progress = completed.lock();
                    let before = *progress;
                    *progress += entries.len();
                    let after = *progress;
                    if before as u64 * 100 / count as u64 != after as u64 * 100 / count as u64 {
                        tx.progress(after as f64 / count as f64);
                    }
                    drop(progress);
                }
            }
            Some(selected)
        })
        .try_reduce(Selection::default, |mut a, b| {
            a.matches += b.matches;
            for hit in b.hits {
                a.retain(hit, limit);
            }
            Some(a)
        })?;
    if cancelled() {
        return None;
    }
    Some(QuickSearchResult {
        hits: selected
            .hits
            .into_sorted_vec()
            .into_iter()
            .map(Candidate::into_hit)
            .collect(),
        has_more: selected.matches > limit,
    })
}
