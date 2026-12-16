use super::{Frame, MAX_RIPPLES};
use iced::widget::shader;
use iced::{Rectangle, wgpu};

const SOURCE: &str = include_str!("pixel_grid.wgsl");

const HEADER: usize = 6;
type Uniforms = [[f32; 4]; HEADER + MAX_RIPPLES];

// Only the expanded player's background uses this pipeline. Its GPU resources
// survive track changes and window resizes.
pub(super) struct Pipeline {
    render: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    linear: bool,
    cells: u32,
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let label = Some("Nightingale pixel grid");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let render = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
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
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label,
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout: &render.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self {
            render,
            buffer,
            group,
            linear: format.is_srgb(),
            cells: 0,
        }
    }
}

impl shader::Primitive for Frame {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        _: &wgpu::Device,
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
        let mut data: Uniforms = [[0.0; 4]; HEADER + MAX_RIPPLES];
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
            data[5] = [color.r, color.g, color.b, 1.0];
        }
        data[HEADER..].copy_from_slice(&self.ripples);
        let columns = (bounds.width / pitch).ceil() as u32;
        let rows = (bounds.height / pitch).ceil() as u32;
        pipeline.cells = columns * rows;
        let bytes = data.map(|row| row.map(f32::to_le_bytes));
        queue.write_buffer(&pipeline.buffer, 0, bytes.as_flattened().as_flattened());
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        pass.set_pipeline(&pipeline.render);
        pass.set_bind_group(0, &pipeline.group, &[]);
        pass.draw(0..4, 0..pipeline.cells);
        true
    }
}
