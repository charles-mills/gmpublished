The two device initializers in `src/lib.rs` and `src/window/compositor.rs` request
`TEXTURE_COMPRESSION_BC` when the adapter supports it. This lets the model
viewer upload compatible VTF mipmaps directly.

Keep the image cache and atlas changes when updating this fork. They manage
GPU memory for addon thumbnails.

`resvg` is built without its default features, and the system font database in
`src/image/vector.rs` is removed. See `../iced_tiny_skia/GMPUBLISHED-PATCH.md`.
