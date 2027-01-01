use std::sync::Arc;

use animemoria_ui::{Fit, Level};
use anti_webui::gpu::{GpuCanvas, GpuFrame, GpuInit, GpuPaint, gpu_canvas, wgpu};

#[derive(Clone, Default)]
pub(super) struct Shown {
    pub serial: u64,
    pub rgba: Arc<Vec<u8>>,
    pub size: (u32, u32),
    pub crop: [f32; 4],
}

impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial && self.crop == other.crop
    }
}

struct Uploaded {
    serial: u64,
    bind: wgpu::BindGroup,
}

pub(super) struct Painter {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    sampler: wgpu::Sampler,
    pixels: wgpu::TextureFormat,
    uploaded: Option<Uploaded>,
}

impl Painter {
    fn upload(&self, shown: &Shown, device: &wgpu::Device, queue: &wgpu::Queue) -> Uploaded {
        let size = wgpu::Extent3d {
            width: shown.size.0,
            height: shown.size.1,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: shown.size.0.max(shown.size.1).max(1).ilog2() + 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.pixels,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let write = |mip_level, rgba: &[u8], (width, height): (u32, u32)| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    mip_level,
                    ..texture.as_image_copy()
                },
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        };
        write(0, &shown.rgba, shown.size);
        for (mip_level, level) in (1..).zip(Level::below(&shown.rgba, shown.size)) {
            write(mip_level, &level.rgba, level.size);
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Uploaded {
            serial: shown.serial,
            bind,
        }
    }
}

fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    }
}

fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                2,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(include_str!("canvas.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl GpuPaint for Painter {
    type Props = Shown;

    fn new(gpu: &GpuInit<'_>) -> Self {
        let layout = layout(gpu.device);
        Self {
            pipeline: pipeline(gpu.device, &layout, gpu.format),
            uniforms: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 48,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            }),
            pixels: if gpu.format.is_srgb() {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            layout,
            uploaded: None,
        }
    }

    fn render(&mut self, shown: &Shown, frame: &mut GpuFrame<'_>) {
        if shown.rgba.is_empty() {
            frame.begin_pass(Some(wgpu::Color::TRANSPARENT));
            return;
        }
        if self
            .uploaded
            .as_ref()
            .is_none_or(|u| u.serial != shown.serial)
        {
            self.uploaded = Some(self.upload(shown, frame.device, frame.queue));
        }
        let [x, y, width, height] = shown.crop;
        let values = [
            frame.size.0 as f32,
            frame.size.1 as f32,
            shown.size.0 as f32,
            shown.size.1 as f32,
            x,
            y,
            width,
            height,
            frame.scale,
            if self.pixels.is_srgb() { 1.0 } else { 0.0 },
            Fit::MARGIN as f32 * frame.scale,
            0.0,
        ];
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
        frame.queue.write_buffer(&self.uniforms, 0, &bytes);
        let mut pass = frame.begin_pass(Some(wgpu::Color::TRANSPARENT));
        if let Some(uploaded) = &self.uploaded {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &uploaded.bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

pub(super) fn canvas(props: impl Fn() -> Shown + 'static) -> GpuCanvas {
    gpu_canvas::<Painter>(props)
}
