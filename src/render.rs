mod mesh;

use std::mem::size_of;
use std::sync::Arc;

use bytemuck::cast_slice;
use glam::{vec3, Mat4};
use log::info;
use wgpu::{
    util::DeviceExt, wgt::DrawIndexedIndirectArgs, BindGroup, BindingType, Buffer,
    BufferBindingType, Device, Queue, RenderPipeline, ShaderStages, Surface,
};
use winit::{dpi::PhysicalSize, window::Window};

use mesh::{Quad, Vertex};

pub struct State {
    window: Arc<Window>,
    device: Device,
    queue: Queue,
    size: PhysicalSize<u32>,
    surface: Surface<'static>,
    surface_format: wgpu::TextureFormat,

    pipeline: RenderPipeline,
    vertex_buffer: Buffer,
    index_buffer: Buffer,
    indirect_buffer: Buffer,
    bind_group: BindGroup,
}

impl State {
    pub async fn new(window: Arc<Window>) -> State {
        info!("Creating WGPU instance");
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        info!("WGPU instance created: {:?}", instance);
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .unwrap();
        info!("WGPU adapter created: {:?}", adapter.get_info());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .unwrap();
        info!("WGPU device and queue created");
        let size = window.inner_size();

        let surface = instance.create_surface(window.clone()).unwrap();
        info!("WGPU surface created");
        let cap = surface.get_capabilities(&adapter);
        info!("WGPU surface capabilities: {:?}", cap.formats);
        let surface_format = cap.formats[0];

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../assets/shader.wgsl").into()),
        });

        let models_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("models_bind_group_layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pipeline_layout"),
            bind_group_layouts: &[&models_bind_group_layout],
            immediate_size: 0,
        });

        let surface_view_format = surface_format.add_srgb_suffix();

        let vertex_buffer_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("render_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_buffer_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_view_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let quad = Quad::new();

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertex_buffer"),
            contents: cast_slice(&quad.vertex_buffer),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("index_buffer"),
            contents: cast_slice(&quad.index_buffer),
            usage: wgpu::BufferUsages::INDEX,
        });

        let transforms = (0..10)
            .map(|i| {
                let angle = (i as f32) * 0.3;
                let translation = 0.05 * i as f32 * vec3(angle.cos(), angle.sin(), 0.0);
                Mat4::from_translation(translation)
            })
            .collect::<Vec<Mat4>>();

        let models_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("models_buffer"),
            contents: cast_slice(&transforms),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let indirect = DrawIndexedIndirectArgs {
            index_count: 6,
            instance_count: transforms.len() as u32,
            first_index: 0,
            base_vertex: 0,
            first_instance: 0,
        };

        let indirect_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("indirect_buffer"),
            contents: cast_slice(&[indirect]),
            usage: wgpu::BufferUsages::INDIRECT,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("models_bind_group"),
            layout: &models_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &models_buffer,
                    offset: 0,
                    size: None,
                }),
            }],
        });

        let state = State {
            window,
            device,
            queue,
            size,
            surface,
            surface_format,
            pipeline,
            vertex_buffer,
            index_buffer,
            indirect_buffer,
            bind_group,
        };

        state.configure_surface();
        info!("WGPU surface configured");
        state
    }

    pub fn get_window(&self) -> &Window {
        &self.window
    }

    fn configure_surface(&self) {
        if self.size.width == 0 || self.size.height == 0 {
            return;
        }

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.surface_format,
            view_formats: vec![self.surface_format.add_srgb_suffix()],
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            width: self.size.width,
            height: self.size.height,
            desired_maximum_frame_latency: 2,
            present_mode: wgpu::PresentMode::AutoVsync,
        };
        self.surface.configure(&self.device, &surface_config);
    }

    pub fn resize(&mut self, new_size: PhysicalSize<u32>) {
        let scale_factor = self.window.scale_factor();
        let logical_size = new_size.to_logical::<u32>(scale_factor);
        info!(
            "Window resized to: {}x{}",
            logical_size.width, logical_size.height
        );

        self.size = new_size;
        self.configure_surface();
    }

    pub fn render(&mut self) {
        if self.size.width == 0 || self.size.height == 0 {
            return;
        }

        let surface_texture = match self.surface.get_current_texture() {
            Ok(tex) => tex,
            Err(err) => {
                use wgpu::SurfaceError;
                match err {
                    SurfaceError::Lost | SurfaceError::Outdated => {
                        self.configure_surface();
                        return;
                    }
                    SurfaceError::Timeout => {
                        return;
                    }
                    SurfaceError::OutOfMemory => {
                        panic!("Out of memory when acquiring next surface texture");
                    }
                    _ => return,
                }
            }
        };
        let texture_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.surface_format.add_srgb_suffix()),
                ..Default::default()
            });

        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut renderpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &texture_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            renderpass.set_pipeline(&self.pipeline);
            renderpass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            renderpass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);

            renderpass.set_bind_group(0, &self.bind_group, &[]);
            renderpass.draw_indexed_indirect(&self.indirect_buffer, 0);
        }

        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        surface_texture.present();
    }
}
