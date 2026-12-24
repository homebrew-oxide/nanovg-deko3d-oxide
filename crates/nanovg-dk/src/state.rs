// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! What the types of [`nanovg`] are in deko3d.

use deko3d::{
    BlendFactor, BlendState, CompareOp, DepthStencilState, Filter, MipFilter, Sampler, StencilOp,
    VtxAttribSize, VtxAttribState, VtxAttribType, WrapMode,
};
use nanovg::{Blend, ImageFlags};

/// The position and the texture coordinate of a vertex.
pub(crate) const ATTRIBUTES: [VtxAttribState; 2] = [attribute(0), attribute(8)];

const fn attribute(offset: u32) -> VtxAttribState {
    VtxAttribState {
        buffer_id: 0,
        is_fixed: false,
        offset,
        size: VtxAttribSize::Size2x32,
        ty: VtxAttribType::Float,
        is_bgra: false,
    }
}

/// There is a sampler for each combination of these flags.
const SAMPLER_FLAGS: [ImageFlags; 4] = [
    ImageFlags::GENERATE_MIPMAPS,
    ImageFlags::NEAREST,
    ImageFlags::REPEAT_X,
    ImageFlags::REPEAT_Y,
];
pub(crate) const SAMPLERS: u32 = 1 << SAMPLER_FLAGS.len();

/// The number of the sampler for an image.
pub(crate) fn sampler_index(flags: ImageFlags) -> u32 {
    let bits = (0..).zip(SAMPLER_FLAGS);
    bits.map(|(bit, flag)| u32::from(flags.contains(flag)) << bit)
        .sum()
}

#[doc(alias = "SamplerType")]
pub(crate) fn sampler(index: u32) -> Sampler {
    let [has_mipmaps, is_nearest, repeats_x, repeats_y] =
        core::array::from_fn(|bit| index & 1 << bit != 0);
    let (filter, mip_filter) = if is_nearest {
        (Filter::Nearest, MipFilter::Nearest)
    } else {
        (Filter::Linear, MipFilter::Linear)
    };
    let wrap_mode = |repeats| {
        if repeats {
            WrapMode::Repeat
        } else {
            WrapMode::ClampToEdge
        }
    };
    Sampler {
        min_filter: filter,
        mag_filter: filter,
        mip_filter: if has_mipmaps {
            mip_filter
        } else {
            MipFilter::None
        },
        wrap_mode: [
            wrap_mode(repeats_x),
            wrap_mode(repeats_y),
            WrapMode::ClampToEdge,
        ],
        ..Sampler::default()
    }
}

pub(crate) fn blend_state(blend: Blend) -> BlendState {
    BlendState {
        src_color_blend_factor: blend_factor(blend.src_rgb),
        dst_color_blend_factor: blend_factor(blend.dst_rgb),
        src_alpha_blend_factor: blend_factor(blend.src_alpha),
        dst_alpha_blend_factor: blend_factor(blend.dst_alpha),
        ..BlendState::default()
    }
}

fn blend_factor(factor: nanovg::BlendFactor) -> BlendFactor {
    match factor {
        nanovg::BlendFactor::Zero => BlendFactor::Zero,
        nanovg::BlendFactor::One => BlendFactor::One,
        nanovg::BlendFactor::SrcColor => BlendFactor::SrcColor,
        nanovg::BlendFactor::OneMinusSrcColor => BlendFactor::InvSrcColor,
        nanovg::BlendFactor::DstColor => BlendFactor::DstColor,
        nanovg::BlendFactor::OneMinusDstColor => BlendFactor::InvDstColor,
        nanovg::BlendFactor::SrcAlpha => BlendFactor::SrcAlpha,
        nanovg::BlendFactor::OneMinusSrcAlpha => BlendFactor::InvSrcAlpha,
        nanovg::BlendFactor::DstAlpha => BlendFactor::DstAlpha,
        nanovg::BlendFactor::OneMinusDstAlpha => BlendFactor::InvDstAlpha,
        nanovg::BlendFactor::SrcAlphaSaturate => BlendFactor::SrcAlphaSaturate,
    }
}

/// Shapes are on top of each other in the order of the calls, so the depth does not matter.
pub(crate) fn flat_state() -> DepthStencilState {
    DepthStencilState {
        depth_test_enable: false,
        depth_write_enable: false,
        ..DepthStencilState::default()
    }
}

/// `pass` is for the front and the back of the triangles.
pub(crate) fn stencil_state(
    compare: CompareOp,
    fail: StencilOp,
    pass: [StencilOp; 2],
) -> DepthStencilState {
    DepthStencilState {
        stencil_test_enable: true,
        stencil_front_compare_op: compare,
        stencil_front_fail_op: fail,
        stencil_front_depth_fail_op: fail,
        stencil_front_pass_op: pass[0],
        stencil_back_compare_op: compare,
        stencil_back_fail_op: fail,
        stencil_back_depth_fail_op: fail,
        stencil_back_pass_op: pass[1],
        ..flat_state()
    }
}
