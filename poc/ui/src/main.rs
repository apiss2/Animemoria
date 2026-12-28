use std::time::{Duration, Instant};

use animemoria_core::{AspectMode, NormRect, PixelRect, Size, crop};
use anti_webui::gpu::{GpuFrame, GpuInit, GpuPaint, gpu_canvas, wgpu};
use anti_webui::prelude::*;

const SOURCE: Size = Size {
    width: 1920,
    height: 1080,
};
const PREVIEW: (f32, f32) = (960.0, 540.0);
const SAMPLE_FRAMES: u32 = 120;

#[derive(Clone, Copy, PartialEq)]
struct View {
    index: u32,
    crop: PixelRect,
}

struct Preview {
    pipeline: wgpu::RenderPipeline,
    texture: wgpu::Texture,
    bind: wgpu::BindGroup,
    pixels: Vec<u8>,
    costs: Vec<Duration>,
    previous: Option<Instant>,
    intervals: Vec<Duration>,
}

const SHADER: &str = r#"
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var smoothing: sampler;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) index: u32) -> Out {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Out;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return textureSample(source, smoothing, in.uv);
}
"#;

fn extent() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: SOURCE.width,
        height: SOURCE.height,
        depth_or_array_layers: 1,
    }
}

fn paint_frame(pixels: &mut [u8], view: View) {
    let PixelRect {
        x,
        y,
        width,
        height,
    } = view.crop;
    for (at, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (column, row) = (at as u32 % SOURCE.width, at as u32 / SOURCE.width);
        let inside = column >= x && column < x + width && row >= y && row < y + height;
        let stripe = ((column + view.index * 12) / 64 + row / 64) % 2;
        let shade = if inside {
            120 + stripe as u8 * 100
        } else {
            30 + stripe as u8 * 30
        };
        *pixel = [shade, shade / 2, 255 - shade, 255];
    }
}

fn percentile(samples: &mut [Duration]) -> f64 {
    samples.sort_unstable();
    samples[samples.len() * 95 / 100].as_secs_f64() * 1000.0
}

impl GpuPaint for Preview {
    type Props = View;

    fn new(gpu: &GpuInit<'_>) -> Self {
        let device = gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("preview"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("preview"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(gpu.format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("preview"),
            size: extent(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let view = texture.create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("preview"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            pipeline,
            texture,
            bind,
            pixels: vec![0; (SOURCE.width * SOURCE.height * 4) as usize],
            costs: Vec::new(),
            previous: None,
            intervals: Vec::new(),
        }
    }

    fn render(&mut self, view: &View, frame: &mut GpuFrame<'_>) {
        paint_frame(&mut self.pixels, *view);
        let began = Instant::now();
        frame.queue.write_texture(
            self.texture.as_image_copy(),
            &self.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SOURCE.width * 4),
                rows_per_image: None,
            },
            extent(),
        );
        {
            let mut pass = frame.begin_pass(Some(wgpu::Color::BLACK));
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.costs.push(began.elapsed());
        if let Some(previous) = self.previous.replace(began) {
            self.intervals.push(began - previous);
        }
        if self.intervals.len() == SAMPLE_FRAMES as usize {
            println!(
                "p95 upload+encode={:.2}ms p95 interval={:.2}ms",
                percentile(&mut self.costs),
                percentile(&mut self.intervals)
            );
            self.costs.clear();
            self.intervals.clear();
        }
    }
}

fn animate(index: Signal<u32>, playing: Signal<bool>) {
    request_frame(move |_| {
        if playing.get_untracked() {
            index.update(|i| *i = i.wrapping_add(1));
            animate(index, playing);
        }
    });
}

fn moved(origin: (f64, f64), delta: (f32, f32)) -> (f64, f64) {
    let step = |from: f64, by: f32, preview: f32| {
        (from + f64::from(by) / f64::from(preview)).clamp(0.0, 0.5)
    };
    (
        step(origin.0, delta.0, PREVIEW.0),
        step(origin.1, delta.1, PREVIEW.1),
    )
}

fn framed(origin: (f64, f64)) -> PixelRect {
    let whole = PixelRect {
        x: 0,
        y: 0,
        width: SOURCE.width,
        height: SOURCE.height,
    };
    NormRect::new(origin.0, origin.1, 0.5, 0.5)
        .and_then(|rect| crop(SOURCE, whole, AspectMode::Free(rect)))
        .unwrap_or(whole)
}

fn main() {
    App::new()
        .title("animemoria-poc-ui")
        .size(1000, 700)
        .run(|| {
            let index = signal(0u32);
            let origin = signal((0.25f64, 0.25f64));
            let playing = signal(true);
            animate(index, playing);

            let canvas = gpu_canvas::<Preview>(move || View {
                index: index.get(),
                crop: framed(origin.get()),
            })
            .w(PREVIEW.0)
            .h(PREVIEW.1)
            .on_grab(move |e| origin.update(|o| *o = moved(*o, (e.delta.x, e.delta.y))));

            let controls = div()
                .flex()
                .gap(8.0_f32)
                .child(button("前のコマ").on_click(move |_| {
                    playing.set(false);
                    index.update(|i| *i = i.wrapping_sub(1));
                }))
                .child(button("次のコマ").on_click(move |_| {
                    playing.set(false);
                    index.update(|i| *i = i.wrapping_add(1));
                }))
                .child(button("再生 / 停止").on_click(move |_| {
                    playing.update(|p| *p = !*p);
                    animate(index, playing);
                }));

            div()
                .flex()
                .flex_col()
                .gap(12.0_f32)
                .p(16.0_f32)
                .child(canvas)
                .child(controls)
                .child(text_input().placeholder("メモ（日本語入力の確認）"))
        })
        .expect("window could not be opened");
}
