# Thumbnail and GIF redesign

In the mixed grid with autoplay disabled on both builds, the new pipeline prepared 16 animation frames over the whole scroll. The original prepared 1,088. Peak process memory fell by 293 MiB. Keeping autoplay enabled still saved 240 MiB. The separate render test found no change in GPU memory.

## How the grid works

1. Installed Addons and My Workshop request posters for prefetch and for visible cards that do not need playback. Search always requests posters. GIF posters scan frame metadata and decode the first frame. Hover is the default for unset preferences. Explicit autoplay settings still apply.
2. A visible hovered card or a visible autoplay card can request playback. The existing image stays visible during the upgrade. On delivery the grid rechecks the row, source, visibility and current demand. Late playback cannot replace a poster after hover ends. Unfocused windows pause playback and stop requesting new animations.
3. Posters and playback use distinct memory keys and share source files on disk. A cached still can serve either request. A cached animation can supply a poster without giving the row its frames. Releasing a row's animation lets the cache evict it. The grid reconciles only the old and new retention windows after the initial scan or a reindex.
4. Workers composite GIF disposal and transparency in order. Opaque independent first frames skip loop priming. Skipped frames contribute their delays to retained frames. Only retained frames get output buffers, which Iced handles share directly. This removes the intermediate sprite atlas and the copy back to separate frames.

| Budget | Original | New |
|---|---:|---:|
| Shared decoded cache | 256 MiB | 64 MiB |
| Interactive jobs in flight | 32 | 8 |
| In-flight ceiling for starting background work | 8 | 2 |
| Prefetch behind / ahead | 1 / 2 viewports | about ⅓ / ⅔ viewport |
| Library warming | Entire metadata-backed library | At most the first 8 entries when the grid is closed |
| Retained grid animation frames | 32 | 16, up to 4 MiB of pixels |

Larger previews retain up to 32 frames and 16 MiB of frame pixels. Long animations can look less smooth in the grid. The cache budget excludes live row references, in-progress decoding, driver allocations and rendering resources.

## Measurements

Medians of six fresh processes per build and workload, alternating A/B and B/A. Raw [scroll measurements](thumbnails.jsonl) and [GPU measurements](thumbnails-gpu.jsonl) include all 48 samples and the medians.

| Scroll workload | Peak RSS, MiB A → B | CPU time, ms A → B | First batch, ms A → B | Full scroll, ms A → B |
|---|---:|---:|---:|---:|
| Mixed, one hover | 349.9 → 56.7 | 900.2 → 182.8 | 304.8 → 31.6 | 849.2 → 142.1 |
| Mixed, autoplay | 349.9 → 109.7 | 912.5 → 570.9 | 310.5 → 66.3 | 864.5 → 530.6 |
| PNG only | 53.0 → 48.7 | 247.2 → 214.0 | 75.9 → 40.8 | 207.0 → 175.5 |

| Scroll workload | Jobs A → B | Prepared animation frames A → B | Largest sampled cache weight, MiB A → B |
|---|---:|---:|---:|
| Mixed, one hover | 100 → 85 | 1,088 → 16 | 255.75 → 25.25 |
| Mixed, autoplay | 100 → 150 | 1,088 → 720 | 255.75 → 64 |
| PNG only | 100 → 84 | 0 → 0 | 25 → 21 |

**Tradeoffs.** The first hover took 8.90 ms to prepare and deliver locally, up from 0.005 ms with frames already prepared. Real latency depends on queueing and source availability. Autoplay does more jobs because prefetched GIFs need an upgrade on entry and evicted animations need decoding again on return. Both costs are included in the scroll figures.

**Scroll method.** The fixture populates a fresh disk source cache for 120 unique URLs with a generated 384×384 PNG and, for every third mixed entry, a 256×256 opaque GIF with 40 frames of 50 ms each. Each format reuses the same file contents across distinct keys. The 960×600 Installed Addons grid moves down 4,800 pixels and back in 240-pixel steps. All 41 positions must have ready images on every visible card. Both builds showed the same 76 distinct cards. Hover enters and leaves the first card once. Each pair uses identical autoplay settings.

The harness runs the grid state, demand queue, cache, worker, decoder and delivery code, draining jobs serially at each position. Linux wait4 records peak RSS and process CPU time including setup and cleanup. Scroll time starts after seeding. First batch includes prefetch. These wall times measure work completion, not first paint or user-visible frame rate. Network, parallel I/O, library warming and the desktop event loop are outside this test. The measurements apply to these workloads, not the entire app or arbitrary libraries.

**GPU method.** A separate process renders the first 12 visible cards with autoplay through Iced WGPU on Vulkan. It advances 125 synthetic ticks of 16 ms each and reads back every 960×600 frame. NVML samples the child PID on GPU 0 approximately every 5 ms. Both builds reached 35.97 MiB in all six runs. Brief peaks can escape sampling. Render and readback times overlapped (A 181.7–197.4 ms, B 178.5–191.8 ms). The test does not establish a GPU speedup or measure utilization. Peak RSS including renderer setup fell from 287.9 to 192.0 MiB. The raw changes field counts differences between consecutive screenshots, including UI transitions.

## Reproduction

Linux x86-64, i9-13900K, RTX 4090, NVIDIA 620.85.02. Optimized Cargo test builds used LTO off and 16 codegen units. The recorded A used a pre-edit working snapshot based on 4c9a40e with unrelated local changes. B used the modified workspace. Both had the same test fixture. To rebuild from the committed base in a fresh directory, use the project development environment with the Steam runtime library on the loader path. Adjust CPU affinity to available cores. The GPU run additionally needs Vulkan on NVIDIA GPU 0 and NVML.

```bash
set -euo pipefail
ab=$(mktemp -d)
mkdir "$ab/a"
git archive 4c9a40e0dde03f906360e8c2db0d49416157dae8 | tar -x -C "$ab/a"
src=crates/app/src
# Add only test hooks and the common workload to A. Exclude B's regression tests.
printf '\n#[cfg(test)]\nmod profile;\n' >> "$ab/a/$src/media/thumbnail_demand.rs"
sed '/^fn poster_upgrades/,$d' "$src/media/thumbnail_demand/profile.rs" | sed '$d' \
  > "$ab/a/$src/media/thumbnail_demand/profile.rs"
printf '\n#[cfg(test)]\n' >> "$ab/a/$src/features/installed_addons.rs"
sed -n '/^pub fn profile_grid/,$p' "$src/features/installed_addons.rs" \
  >> "$ab/a/$src/features/installed_addons.rs"
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_TARGET_DIR="$ab/build"
build_profile() {
  cargo test --locked --release --manifest-path "$1" -p gmpublished --bin gmpublished \
    --no-run --message-format=json > "$ab/build.jsonl"
  cp "$(python3 -c 'import json,sys
print(next(m["executable"] for m in map(json.loads,sys.stdin)
           if m.get("executable") and m["target"]["name"] == "gmpublished"))' \
    < "$ab/build.jsonl")" "$ab/$2"
}
build_profile "$ab/a/Cargo.toml" A
build_profile Cargo.toml B
taskset -c 6 python3 benchmarks/thumbnails.py "$ab/A" "$ab/B" > "$ab/scroll.jsonl"
WGPU_BACKEND=vulkan taskset -c 6-9 python3 benchmarks/thumbnails.py \
  "$ab/A" "$ab/B" --gpu > "$ab/gpu.jsonl"
grep summary "$ab/scroll.jsonl" "$ab/gpu.jsonl"
```

The [runner](thumbnails.py) also accepts an explicit glibc loader with `--loader` for Nix builds. The [fixture](../crates/app/src/media/thumbnail_demand/profile.rs) is test-only and the profiling test is ignored in regular runs.
