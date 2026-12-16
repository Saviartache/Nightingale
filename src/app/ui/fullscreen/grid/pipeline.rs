use super::{Frame, LAYERS, MAX_RIPPLES, matte, tuning};
use iced::advanced::image;
use iced::widget::shader;
use iced::{Rectangle, wgpu};

const SOURCE: &str = concat!(
    include_str!("pixel_grid.wgsl"),
    "\n",
    include_str!("line_effects.wgsl")
);

const HEADER: usize = 8 + LAYERS;
const TEXTURE_SIDE: u32 = 128;
const EFFECTS: usize = HEADER + MAX_RIPPLES;
const TUNING: usize = EFFECTS + 4;
const HISTORY: usize = TUNING + tuning::ROWS;
const ROWS: usize = HISTORY + 4 * 3;
type Uniforms = [[f32; 4]; ROWS];

// Iced shares one pipeline per primitive type. During a transition the top
// layer reuses the already prepared grid to fade all controls as a group.
#[derive(Debug)]
pub(super) struct Layer(pub(super) Option<Frame>);

// Only the expanded player's background uses this pipeline. Its GPU resources
// survive track changes and window resizes.
pub(super) struct Pipeline {
    programs: [Program; 2],
    custom: bool,
    buffer: wgpu::Buffer,
    texture: wgpu::Texture,
    uploaded: [Option<image::Id>; LAYERS],
    linear: bool,
    cells: u32,
    fading: bool,
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let label = Some("Nightingale pixel grid");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label,
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let texture = album_texture(device);
        let view = texture.create_view(&Default::default());
        // Compile the original path without any effect branches. Both variants
        // share the same uniforms and artwork, including during control fades.
        let programs = [false, true]
            .map(|custom| Program::new(device, format, &module, &buffer, &view, custom));
        Self {
            programs,
            custom: false,
            buffer,
            texture,
            uploaded: [None; LAYERS],
            linear: format.is_srgb(),
            cells: 0,
            fading: false,
        }
    }
}

struct Program {
    render: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
}

impl Program {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        module: &wgpu::ShaderModule,
        buffer: &wgpu::Buffer,
        view: &wgpu::TextureView,
        custom: bool,
    ) -> Self {
        let label = Some("Nightingale pixel grid");
        let options = wgpu::PipelineCompilationOptions {
            constants: &[("custom", f64::from(custom))],
            ..Default::default()
        };
        let render = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label,
            layout: None,
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: options.clone(),
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: options,
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout: &render.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
            ],
        });
        Self { render, group }
    }
}

fn album_texture(device: &wgpu::Device) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Nightingale album thumbnail"),
        size: wgpu::Extent3d {
            width: TEXTURE_SIDE,
            height: TEXTURE_SIDE,
            depth_or_array_layers: LAYERS as u32,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // The shader converts its final composite to linear light.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

impl Pipeline {
    fn upload(&mut self, queue: &wgpu::Queue, layer: usize, cover: &image::Handle) -> f32 {
        let image::Handle::Rgba {
            id,
            width,
            height,
            pixels,
        } = cover
        else {
            return 0.0;
        };
        if !(1..=TEXTURE_SIDE).contains(width)
            || width != height
            || pixels.len() != (*width * *height * 4) as usize
        {
            return 0.0;
        }
        // The cached preview and its replacement icon have distinct handles.
        if self.uploaded[layer] != Some(*id) {
            let masked = matte::soften(pixels, *width as usize);
            let mut destination = self.texture.as_image_copy();
            destination.origin.z = layer as u32;
            queue.write_texture(
                destination,
                masked.as_deref().unwrap_or(pixels),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(*width * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: *width,
                    height: *height,
                    depth_or_array_layers: 1,
                },
            );
            self.uploaded[layer] = Some(*id);
        }
        *width as f32
    }
}

impl shader::Primitive for Layer {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        _: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &shader::Viewport,
    ) {
        if let Some(frame) = &self.0 {
            frame.prepare(pipeline, queue, bounds, viewport);
        }
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let vertices = if self.0.is_some() {
            0..4
        } else if pipeline.fading {
            4..8
        } else {
            return true;
        };
        let program = &pipeline.programs[usize::from(pipeline.custom)];
        pass.set_pipeline(&program.render);
        pass.set_bind_group(0, &program.group, &[]);
        pass.draw(vertices, 0..pipeline.cells);
        true
    }
}

impl Frame {
    fn write_effects(&self, data: &mut Uniforms) {
        let fx = &self.options.effects;
        data[EFFECTS + 3] = [fx.thickness, fx.spacing, fx.detail, fx.vertical_gap];
        data[TUNING..HISTORY].copy_from_slice(&tuning::uniforms(fx));
        if !fx.has_filters() {
            return;
        }
        data[7][1] = 1.0;
        data[EFFECTS] = [fx.blur, fx.bloom, fx.outline, fx.sparkle];
        data[EFFECTS + 1] = [fx.trails, fx.echo, fx.mirror, fx.twist];
        data[EFFECTS + 2] = [fx.prism, fx.spectrum, fx.pulse, fx.glitch];
        if fx.trails > 0.0 || fx.echo > 0.0 {
            let (samples, _) = data[HISTORY..].as_chunks_mut::<3>();
            for (rows, tap) in samples.iter_mut().zip(self.taps) {
                rows[0][..3].copy_from_slice(&tap.phases);
                rows[1][..3].copy_from_slice(&tap.bend);
                rows[2] = tap.audio;
            }
        }
    }

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &shader::Viewport,
    ) {
        let scale = viewport.scale_factor();
        let min_pitch = (bounds.area() / 400_000.0).sqrt();
        let pitch = ((7.0 / self.options.density).max(min_pitch) * scale)
            .round()
            .max(3.0);
        let pixel = (self.options.pixel_size * scale)
            .round()
            .clamp(1.0, pitch - 1.0);
        let pitch = pitch / scale;
        let mut data: Uniforms = [[0.0; 4]; ROWS];
        data[0] = [bounds.width, bounds.height, pitch, pixel / scale];
        data[1] = [
            self.options.glow,
            scale,
            f32::from(pipeline.linear),
            self.corner,
        ];
        let [bass, mid, treble] = self.phases;
        data[2] = [bass, mid, treble, f32::from(self.queue)];
        let [bass, mid, treble] = self.bend;
        data[3] = [bass, mid, treble, self.count as f32];
        data[4] = self.audio;
        if let Some(color) = self.accent {
            data[5] = [color.r, color.g, color.b, color.a];
        }
        data[6] = [self.album.x, self.album.y, self.album.width, 0.0];
        data[7][0] = self.fade;
        if self.album.width > 0.0 {
            let mut count = 0;
            for (i, slot) in self.layers.iter().enumerate() {
                let Some(art) = slot else { continue };
                let side = pipeline.upload(queue, i, &art.cover);
                if side > 0.0 {
                    let [early, late] = art.weight;
                    data[8 + count] = [side, i as f32, early, late];
                    count += 1;
                }
            }
            data[6][3] = count as f32;
        }
        pipeline.fading = self.fade > 0.0 && self.fade < 1.0;
        data[HEADER..EFFECTS].copy_from_slice(&self.ripples);
        pipeline.custom = self.options.effects.is_active();
        if pipeline.custom {
            self.write_effects(&mut data);
        }
        let columns = (bounds.width / pitch).ceil() as u32;
        let rows = (bounds.height / pitch).ceil() as u32;
        pipeline.cells = columns * rows;
        let bytes = data.map(|row| row.map(f32::to_le_bytes));
        queue.write_buffer(&pipeline.buffer, 0, bytes.as_flattened().as_flattened());
    }
}
