use super::{BcFormat, ResolvedBcMip, wgpu};

#[derive(Clone, Copy, Debug)]
pub(super) struct TextureUploadLevel<'a> {
    pub(super) rgba: &'a [u8],
    pub(super) width: u32,
    pub(super) height: u32,
}

impl TextureUploadLevel<'_> {
    pub(super) fn is_valid(self) -> bool {
        texture_rgba_len(self.width, self.height).is_some_and(|len| len == self.rgba.len())
    }
}

pub(super) fn write_texture_level(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    mip_level: u32,
    level: TextureUploadLevel<'_>,
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        level.rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(level.width.max(1) * 4),
            rows_per_image: Some(level.height.max(1)),
        },
        wgpu::Extent3d {
            width: level.width.max(1),
            height: level.height.max(1),
            depth_or_array_layers: 1,
        },
    );
}

pub(super) fn bc_texture_format(format: BcFormat) -> wgpu::TextureFormat {
    match format {
        BcFormat::Bc1 => wgpu::TextureFormat::Bc1RgbaUnormSrgb,
        BcFormat::Bc2 => wgpu::TextureFormat::Bc2RgbaUnormSrgb,
        BcFormat::Bc3 => wgpu::TextureFormat::Bc3RgbaUnormSrgb,
    }
}

pub(super) fn bc_mip_is_valid(format: BcFormat, mip: &ResolvedBcMip) -> bool {
    bc_mip_byte_len(format, mip.width, mip.height).is_some_and(|len| len == mip.data.len())
}

pub(super) fn write_bc_texture_level(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    mip_level: u32,
    format: BcFormat,
    mip: &ResolvedBcMip,
) {
    let width = mip.width.max(1);
    let height = mip.height.max(1);
    let block_bytes = format.block_bytes();
    let blocks_wide = width.div_ceil(4);
    let blocks_high = height.div_ceil(4);
    let row_bytes = blocks_wide * block_bytes;
    let padded_row_bytes = align_to(row_bytes, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let upload;
    let data = if padded_row_bytes == row_bytes {
        mip.data.as_slice()
    } else {
        let Some(padded_len) = usize::try_from(padded_row_bytes)
            .ok()
            .and_then(|row| row.checked_mul(usize::try_from(blocks_high).ok()?))
        else {
            return;
        };
        let Some(row_bytes_usize) = usize::try_from(row_bytes).ok() else {
            return;
        };
        let Some(padded_row_bytes_usize) = usize::try_from(padded_row_bytes).ok() else {
            return;
        };
        upload = padded_bc_rows(
            &mip.data,
            row_bytes_usize,
            padded_row_bytes_usize,
            usize::try_from(blocks_high)
                .expect("u32 texture block counts fit usize on supported targets"),
            padded_len,
        );
        upload.as_slice()
    };
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(padded_row_bytes),
            rows_per_image: Some(blocks_high),
        },
        wgpu::Extent3d {
            width: blocks_wide * 4,
            height: blocks_high * 4,
            depth_or_array_layers: 1,
        },
    );
}

pub(super) fn padded_bc_rows(
    data: &[u8],
    row_bytes: usize,
    padded_row_bytes: usize,
    rows: usize,
    padded_len: usize,
) -> Vec<u8> {
    let mut padded = vec![0_u8; padded_len];
    for row in 0..rows {
        let source_start = row.saturating_mul(row_bytes);
        let source_end = source_start.saturating_add(row_bytes);
        let target_start = row.saturating_mul(padded_row_bytes);
        let target_end = target_start.saturating_add(row_bytes);
        if let (Some(source), Some(target)) = (
            data.get(source_start..source_end),
            padded.get_mut(target_start..target_end),
        ) {
            target.copy_from_slice(source);
        }
    }
    padded
}

pub(super) fn align_to(value: u32, alignment: u32) -> u32 {
    if alignment == 0 {
        value
    } else {
        value.div_ceil(alignment) * alignment
    }
}

pub(super) fn bc_mip_byte_len(format: BcFormat, width: u32, height: u32) -> Option<usize> {
    let blocks = width
        .max(1)
        .div_ceil(4)
        .checked_mul(height.max(1).div_ceil(4))?;
    let bytes = blocks.checked_mul(format.block_bytes())?;
    usize::try_from(bytes).ok()
}

pub(super) fn decode_bc_texture(
    format: BcFormat,
    width: u32,
    height: u32,
    data: &[u8],
) -> Option<Vec<u8>> {
    vformats::vtf::decode_bc_rgba(format, width, height, data, &vformats::Limits::default())
        .ok()
        .map(|image| image.rgba)
}

pub(super) fn texture_rgba_len(width: u32, height: u32) -> Option<usize> {
    let pixels = u64::from(width).checked_mul(u64::from(height))?;
    let bytes = pixels.checked_mul(4)?;
    usize::try_from(bytes).ok()
}

#[cfg(test)]
mod tests {
    use vformats::vtf::VtfFormat;

    use super::*;
    use crate::test_support::fixture_vtf_bytes;

    #[test]
    fn software_bc_decoder_matches_vtf_decode_for_solid_blocks() {
        let fixtures = [
            (
                BcFormat::Bc1,
                VtfFormat::Dxt1,
                solid_bc1_color_block(0xf800),
            ),
            (
                BcFormat::Bc2,
                VtfFormat::Dxt3,
                solid_bc2_color_block(0x07e0, 0x0f),
            ),
            (
                BcFormat::Bc3,
                VtfFormat::Dxt5,
                solid_bc3_color_block(0x001f, 255),
            ),
        ];

        for (format, image_format, block) in fixtures {
            let bytes = bc_vtf_bytes(4, 4, image_format, &block);
            let decoded = crate::bridge::materials::decode_vtf_rgba(&bytes).expect("vtf decode");
            let software = decode_bc_texture(format, decoded.width, decoded.height, &block)
                .expect("BC decode");

            assert_eq!(software.len(), decoded.rgba.len());
            for (actual, expected) in software.iter().zip(decoded.rgba.iter()) {
                assert!(
                    actual.abs_diff(*expected) <= 8,
                    "format {format:?}: {actual} != {expected}"
                );
            }
        }
    }

    fn solid_bc1_color_block(color: u16) -> Vec<u8> {
        let mut block = vec![0_u8; 8];
        block[0..2].copy_from_slice(&color.to_le_bytes());
        block
    }

    fn solid_bc2_color_block(color: u16, alpha_nibble: u8) -> Vec<u8> {
        let mut block = vec![0_u8; 16];
        let alpha_byte = (alpha_nibble & 0x0f) | ((alpha_nibble & 0x0f) << 4);
        block[0..8].fill(alpha_byte);
        block[8..10].copy_from_slice(&color.to_le_bytes());
        block
    }

    fn solid_bc3_color_block(color: u16, alpha: u8) -> Vec<u8> {
        let mut block = vec![0_u8; 16];
        block[0] = alpha;
        block[1] = 0;
        block[8..10].copy_from_slice(&color.to_le_bytes());
        block
    }

    fn bc_vtf_bytes(width: u16, height: u16, format: VtfFormat, block: &[u8]) -> Vec<u8> {
        fixture_vtf_bytes(width, height, format, &[block])
    }
}
