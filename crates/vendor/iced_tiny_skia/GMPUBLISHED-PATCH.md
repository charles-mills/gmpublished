Based on Iced 0.14.1 (MIT). See `LICENSE`.

`resvg` is built without its default features, and the system font database in
`src/vector.rs` is removed. SVGs render without `<text>` and `<image>` elements.
`iced_wgpu` carries the same change. Keep both in sync: Cargo merges features,
so either crate can bring the text shaper and image decoders back.
