use crate::formats::bntx::format::ChannelFormat;
use crate::formats::bntx::image::RgbaImage;
use crate::{Error, Result};

const ASTC_PRESET: ctt_astcenc::Preset = ctt_astcenc::Preset::Medium;

pub(crate) fn encode_astc(img: &RgbaImage, ch: ChannelFormat, srgb: bool) -> Result<Vec<u8>> {
    use ctt_astcenc::{Context, Flags, Profile, Swizzle, bindings, config_init};

    let (bw, bh) = ch.block_dim();
    let profile = if srgb { Profile::LdrSrgb } else { Profile::Ldr };

    let config = config_init(profile, bw, bh, 1, ASTC_PRESET, Flags::USE_DECODE_UNORM8)
        .map_err(|e| Error::decode(format!("ASTC config: {e}")))?;
    let mut ctx = Context::new(&config).map_err(|e| Error::decode(format!("ASTC ctx: {e}")))?;

    let blocks_x = img.width.div_ceil(bw) as usize;
    let blocks_y = img.height.div_ceil(bh) as usize;
    let mut out = vec![0u8; blocks_x * blocks_y * 16];

    let mut buf = img.data.clone();
    let mut plane: *mut core::ffi::c_void = buf.as_mut_ptr().cast();
    let mut image = bindings::astcenc_image {
        dim_x: img.width,
        dim_y: img.height,
        dim_z: 1,
        data_type: bindings::astcenc_type_ASTCENC_TYPE_U8,
        data: &raw mut plane,
    };

    ctx.compress(&mut image, Swizzle::IDENTITY, &mut out)
        .map_err(|e| Error::decode(format!("ASTC encode: {e}")))?;
    Ok(out)
}

fn padded_bc_image(image: &RgbaImage) -> std::borrow::Cow<'_, RgbaImage> {
    let width = image.width.div_ceil(4) * 4;
    let height = image.height.div_ceil(4) * 4;
    if (width, height) == (image.width, image.height) {
        return std::borrow::Cow::Borrowed(image);
    }

    let mut data = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let source_x = x.min(image.width - 1);
            let source_y = y.min(image.height - 1);
            let offset = (source_y as usize * image.width as usize + source_x as usize) * 4;
            data.extend_from_slice(&image.data[offset..offset + 4]);
        }
    }

    std::borrow::Cow::Owned(RgbaImage {
        width,
        height,
        data,
    })
}

pub(crate) fn encode_bc4(img: &RgbaImage) -> Vec<u8> {
    let img = padded_bc_image(img);
    let r: Vec<u8> = img.data.chunks_exact(4).map(|p| p[0]).collect();
    let surf = intel_tex_2::RSurface {
        width: img.width,
        height: img.height,
        stride: img.width,
        data: &r,
    };
    intel_tex_2::bc4::compress_blocks(&surf)
}

pub(crate) fn encode_bc5(img: &RgbaImage) -> Vec<u8> {
    let img = padded_bc_image(img);
    let rg: Vec<u8> = img
        .data
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1]])
        .collect();
    let surf = intel_tex_2::RgSurface {
        width: img.width,
        height: img.height,
        stride: img.width * 2,
        data: &rg,
    };
    intel_tex_2::bc5::compress_blocks(&surf)
}

pub(crate) fn encode_bc7(img: &RgbaImage) -> Vec<u8> {
    let img = padded_bc_image(img);
    let surf = intel_tex_2::RgbaSurface {
        width: img.width,
        height: img.height,
        stride: img.width * 4,
        data: &img.data,
    };
    intel_tex_2::bc7::compress_blocks(&intel_tex_2::bc7::alpha_basic_settings(), &surf)
}
