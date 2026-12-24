// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Frosted glass on the GPU (`blur.wgsl`), the twin of `blur_backdrop` in software.rs: for each `BackdropBlur` quad the
//! frame drawn so far is copied out of its region, blurred by three horizontal and three vertical box passes (same
//! half-width, same clamped edges as the software) and laid back under the quad's mask. Only the region is touched (the
//! header veil: the 190 pt strip), the rest of the frame stays in the target.

use crate::draw_list::{DrawQuad, blur_saturation};
use crate::wgpu_renderer::GpuContext;

const SHADER: &str = include_str!("blur.wgsl");
/// Bytes of one `Params` block of `blur.wgsl` (seven vec4).
const PARAMS_BYTES: u64 = 10 * 16;
/// Uniform slots per glass quad: six box passes and the composite.
const SLOTS: usize = 7;

/// The work of one glass quad.
pub(crate) struct BlurOp {
    /// Position of the quad in the list (its tint is drawn after the blur, with the quads that follow).
    pub index: usize,
    /// Region in frame pixels: x0, y0, w, h.
    region: [u32; 4],
    /// `Params` of the composite (the box passes set `dir_b` of their own copy).
    params: [f32; 40],
}

impl BlurOp {
    /// The op of quad `q` (list position `index`) in a frame of `frame` pixels at `s` pixels per point; `None` when the
    /// software would leave the frame alone too (no blur radius or nothing on screen).
    pub(crate) fn plan(
        index: usize,
        q: &DrawQuad,
        s: f32,
        frame: (u32, u32),
        window_corner: f32,
    ) -> Option<BlurOp> {
        // The same numbers as `blur_backdrop` in software.rs.
        let sigma = (q.blur * s * 0.5).max(0.0);
        let b = (sigma * 0.9).round();
        let (width, height) = (frame.0 as f32, frame.1 as f32);
        let r = &q.rect;
        let x0 = (r.x * s).max(q.clip[0] * s).floor().max(0.0);
        let y0 = (r.y * s).max(q.clip[1] * s).floor().max(0.0);
        let x1 = (r.max_x() * s)
            .min(q.clip[2] * s)
            .ceil()
            .min(width)
            .max(0.0);
        let y1 = (r.max_y() * s)
            .min(q.clip[3] * s)
            .ceil()
            .min(height)
            .max(0.0);
        if b < 1.0 || q.blur_share <= 0.0 || x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (hx, hy) = (r.w * s * 0.5, r.h * s * 0.5);
        let radii = q.radii.to_array().map(|v| v * s);
        let rc = q.round_clip;
        // The tint folded into the pass (saturated glass only, see `backdrop_blur_saturated`).
        let tint = if q.uv[3] > 0.0 {
            q.color2.to_array()
        } else {
            [0.0; 4]
        };
        #[rustfmt::skip]
        let params = [
            0.0, 0.0, b, q.blur_share.min(1.0),
            x0, y0, x1 - x0, y1 - y0,
            r.x * s + hx, r.y * s + hy, hx, hy,
            radii[0], radii[1], radii[2], radii[3],
            q.uv[0], q.uv[1], if q.uv[2] > 0.0 { 1.0 } else { 0.0 }, window_corner,
            rc[0] * s, rc[1] * s, rc[2] * s, rc[3] * s,
            rc[4] * s, width, height, blur_saturation(q),
            tint[0], tint[1], tint[2], tint[3],
            q.gradient[0], q.gradient[1], q.gradient[2], q.gradient[3],
            q.border_color.r, q.border_color.g, q.border_color.b, 0.0,
        ];
        Some(BlurOp {
            index,
            region: [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32],
            params,
        })
    }

    fn size(&self) -> (u32, u32) {
        (self.region[2], self.region[3])
    }
}

/// Textures of one region size: the copy of the frame and the two ping-pong targets, with their bind groups.
struct Region {
    size: (u32, u32),
    copy: wgpu::Texture,
    a_view: wgpu::TextureView,
    b_view: wgpu::TextureView,
    /// Bind groups reading the copy, `a` and `b` (dynamic offset into the params buffer).
    groups: [wgpu::BindGroup; 3],
}

/// Pipelines and per-size textures of the GPU glass.
pub(crate) struct BlurKit {
    layout: wgpu::BindGroupLayout,
    box_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// Format of the frame (the copy has to match it).
    frame_format: wgpu::TextureFormat,
    /// Format between the box passes: `Rgba16Float` where it renders and filters, else the frame's 8 bits.
    inter: wgpu::TextureFormat,
    stride: u64,
    params: Option<(wgpu::Buffer, u64)>,
    regions: Vec<Region>,
    bytes: Vec<u8>,
}

impl BlurKit {
    pub(crate) fn new(ctx: &GpuContext, frame_format: wgpu::TextureFormat) -> BlurKit {
        let device = ctx.device();
        let half = ctx
            .adapter()
            .get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
        let inter = if half
            .allowed_usages
            .contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING)
            && half
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::FILTERABLE)
        {
            wgpu::TextureFormat::Rgba16Float
        } else {
            frame_format
        };
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("swiftly-render glass"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("swiftly-render glass bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(PARAMS_BYTES),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // The sharp copy of the frame, for the composite of a fading glass.
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("swiftly-render glass layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |label, vs, fs, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let box_pipeline = pipeline("swiftly-render glass box", "vs_full", "fs_box", inter, None);
        let composite_pipeline = pipeline(
            "swiftly-render glass composite",
            "vs_region",
            "fs_composite",
            frame_format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("swiftly-render glass sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let align = u64::from(device.limits().min_uniform_buffer_offset_alignment.max(1));
        BlurKit {
            layout,
            box_pipeline,
            composite_pipeline,
            sampler,
            frame_format,
            inter,
            stride: PARAMS_BYTES.next_multiple_of(align),
            params: None,
            regions: Vec::new(),
            bytes: Vec::new(),
        }
    }

    /// Writes the parameters of `ops` and makes the textures their regions need. Call before [`BlurKit::encode`].
    pub(crate) fn prepare(&mut self, ctx: &GpuContext, ops: &[BlurOp]) {
        let device = ctx.device();
        let need = (ops.len() * SLOTS) as u64 * self.stride;
        if self.params.as_ref().is_none_or(|(_, cap)| *cap < need) {
            let cap = need.next_power_of_two().max(16 * self.stride);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("swiftly-render glass params"),
                size: cap,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.params = Some((buffer, cap));
            // The bind groups point at the old buffer.
            self.regions.clear();
        }
        self.bytes.clear();
        for op in ops {
            for slot in 0..SLOTS {
                let mut p = op.params;
                if slot < 6 {
                    // Horizontal first, as the software: H, V, H, V, H, V.
                    (p[0], p[1]) = if slot % 2 == 0 {
                        (1.0, 0.0)
                    } else {
                        (0.0, 1.0)
                    };
                }
                let start = self.bytes.len();
                self.bytes.extend(p.iter().flat_map(|f| f.to_le_bytes()));
                self.bytes.resize(start + self.stride as usize, 0);
            }
        }
        let Some((buffer, _)) = &self.params else {
            return;
        };
        ctx.queue().write_buffer(buffer, 0, &self.bytes);
        // A handful of sizes stay (the veil's layers keep theirs while a page scrolls); a resize starts over.
        if self.regions.len() > 16 {
            self.regions.clear();
        }
        for op in ops {
            if !self.regions.iter().any(|r| r.size == op.size()) {
                let region = self.make_region(device, buffer, op.size());
                self.regions.push(region);
            }
        }
    }

    fn make_region(
        &self,
        device: &wgpu::Device,
        params: &wgpu::Buffer,
        size: (u32, u32),
    ) -> Region {
        let texture = |label, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let copy = texture(
            "swiftly-render glass copy",
            self.frame_format,
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let pingpong =
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let a = texture("swiftly-render glass a", self.inter, pingpong);
        let b = texture("swiftly-render glass b", self.inter, pingpong);
        let copy_view = copy.create_view(&Default::default());
        let a_view = a.create_view(&Default::default());
        let b_view = b.create_view(&Default::default());
        let group = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("swiftly-render glass"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: params,
                            offset: 0,
                            size: wgpu::BufferSize::new(PARAMS_BYTES),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&copy_view),
                    },
                ],
            })
        };
        let groups = [group(&copy_view), group(&a_view), group(&b_view)];
        Region {
            size,
            copy,
            a_view,
            b_view,
            groups,
        }
    }

    /// Records op `k` of the slice given to [`BlurKit::prepare`]: copies its region out of `frame` (the texture behind
    /// `target`, with `COPY_SRC`), blurs it and lays it back into `target` under the quad's mask.
    pub(crate) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        k: usize,
        op: &BlurOp,
        frame: &wgpu::Texture,
        target: &wgpu::TextureView,
    ) {
        let Some(region) = self.regions.iter().find(|r| r.size == op.size()) else {
            return;
        };
        let [x0, y0, w, h] = op.region;
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: frame,
                mip_level: 0,
                origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            region.copy.as_image_copy(),
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let offset = |slot: usize| ((k * SLOTS + slot) as u64 * self.stride) as u32;
        // copy -> a -> b -> a -> b -> a -> b
        for slot in 0..6 {
            let (read, write) = match slot {
                0 => (&region.groups[0], &region.a_view),
                s if s % 2 == 1 => (&region.groups[1], &region.b_view),
                _ => (&region.groups[2], &region.a_view),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("swiftly-render glass box"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: write,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.box_pipeline);
            pass.set_bind_group(0, read, &[offset(slot)]);
            pass.draw(0..3, 0..1);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("swiftly-render glass composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.composite_pipeline);
        pass.set_bind_group(0, &region.groups[2], &[offset(6)]);
        pass.draw(0..6, 0..1);
    }
}
