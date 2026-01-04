use std::sync::Arc;

use log::info;
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use wgpu::util::DeviceExt;

struct State {
    window: Arc<Window>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    size: winit::dpi::PhysicalSize<u32>,
    surface: wgpu::Surface<'static>,
    surface_format: wgpu::TextureFormat,

    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    num_indices: u32,
    indirect_buffer: wgpu::Buffer,
    // Bind group carrying per-mesh model matrices
    bind_group: wgpu::BindGroup,
}

impl State {
    async fn new(window: Arc<Window>) -> State {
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

        // Create shader module from assets (embedded at compile-time)
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../assets/shader.wgsl").into()),
        });

        // Create a bind group layout for a readonly storage buffer (models)
        let models_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("models_bind_group_layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        // Pipeline layout includes the models bind group layout
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pipeline_layout"),
            bind_group_layouts: &[&models_bind_group_layout],
            immediate_size: 0,
        });

        let surface_view_format = surface_format.add_srgb_suffix();

        // Vertex buffer layout: vec2<f32> position + vec3<f32> color -> 20 bytes
        let vertex_buffer_layout = wgpu::VertexBufferLayout {
            array_stride: 5 * 4,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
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

        // Simple rectangle vertex data
        let vertex_data: [f32; 20] = [
            // position(x,y), color(r,g,b)
            -0.5, -0.5, 1.0, 0.0, 0.0, // 0
            0.5, -0.5, 0.0, 1.0, 0.0, // 1
            0.5, 0.5, 0.0, 0.0, 1.0, // 2
            -0.5, 0.5, 1.0, 1.0, 0.0, // 3
        ];

        // Indices for two triangles
        let index_data: [u16; 6] = [0, 1, 2, 2, 3, 0];

        // Build bytes for vertex buffer
        let mut vertex_bytes: Vec<u8> = Vec::with_capacity(vertex_data.len() * 4);
        for f in &vertex_data {
            vertex_bytes.extend(&f.to_le_bytes());
        }

        // Build bytes for index buffer
        let mut index_bytes: Vec<u8> = Vec::with_capacity(index_data.len() * 2);
        for i in &index_data {
            index_bytes.extend(&i.to_le_bytes());
        }

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertex_buffer"),
            contents: &vertex_bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("index_buffer"),
            contents: &index_bytes,
            usage: wgpu::BufferUsages::INDEX,
        });

        let num_indices = index_data.len() as u32;

        // Create an indirect draw buffer: [index_count, instance_count, first_index, base_vertex (i32), first_instance]
        // We'll draw 2 instances in a single indirect draw call so that each instance
        // can index a different model matrix in the SSBO.
        let mut indirect_bytes: Vec<u8> = Vec::with_capacity(5 * 4);
        indirect_bytes.extend(&6u32.to_le_bytes()); // index_count
        indirect_bytes.extend(&2u32.to_le_bytes()); // instance_count (draw 2 instances)
        indirect_bytes.extend(&0u32.to_le_bytes()); // first_index
        indirect_bytes.extend(&(0i32.to_le_bytes())); // base_vertex
        indirect_bytes.extend(&0u32.to_le_bytes()); // first_instance

        let indirect_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("indirect_buffer"),
            contents: &indirect_bytes,
            usage: wgpu::BufferUsages::INDIRECT,
        });

        // Prepare a models buffer with two 4x4 matrices (column-major):
        // - first: identity
        // - second: translate +0.8 on X so the second instance is offset
        let mat0: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let mat1: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.8, 0.0, 0.0, 1.0,
        ];

        let mut models_bytes: Vec<u8> = Vec::with_capacity(16 * 4 * 2);
        for f in &mat0 {
            models_bytes.extend(&f.to_le_bytes());
        }
        for f in &mat1 {
            models_bytes.extend(&f.to_le_bytes());
        }

        let models_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("models_buffer"),
            contents: &models_bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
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
            num_indices,
            indirect_buffer,
            bind_group,
        };

        // Configure surface for the first time
        state.configure_surface();
        info!("WGPU surface configured");
        state
    }

    fn get_window(&self) -> &Window {
        &self.window
    }

    fn configure_surface(&self) {
        if self.size.width == 0 || self.size.height == 0 {
            // Surface size is zero in at least one dimension.
            // Skip configuring the surface until we have a non-zero size.
            return;
        }

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.surface_format,
            // Request compatibility with the sRGB-format texture view we‘re going to create later.
            view_formats: vec![self.surface_format.add_srgb_suffix()],
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            width: self.size.width,
            height: self.size.height,
            desired_maximum_frame_latency: 2,
            present_mode: wgpu::PresentMode::AutoVsync,
        };
        self.surface.configure(&self.device, &surface_config);
    }

    fn resize(&mut self, new_size: winit::dpi::PhysicalSize<u32>) {
        let scale_factor = self.window.scale_factor();
        let logical_size = new_size.to_logical::<u32>(scale_factor);
        info!(
            "Window resized to: {}x{}",
            logical_size.width, logical_size.height
        );

        self.size = new_size;
        // reconfigure the surface
        self.configure_surface();
    }

    fn render(&mut self) {
        // Skip rendering when one of the surface dimensions is zero.
        if self.size.width == 0 || self.size.height == 0 {
            return;
        }

        // Try to acquire the next surface texture. If this fails (for example
        // when the window is minimized or the surface is lost), handle the
        // error gracefully instead of panicking.
        let surface_texture = match self.surface.get_current_texture() {
            Ok(tex) => tex,
            Err(err) => {
                use wgpu::SurfaceError;
                match err {
                    SurfaceError::Lost | SurfaceError::Outdated => {
                        // The surface needs to be reconfigured when lost or outdated.
                        self.configure_surface();
                        return;
                    }
                    SurfaceError::Timeout => {
                        // Skip this frame and try again later.
                        return;
                    }
                    SurfaceError::OutOfMemory => {
                        // Out of memory is fatal for the GPU; propagate a panic.
                        panic!("Out of memory when acquiring next surface texture");
                    }
                    // For any other errors, skip rendering this frame.
                    _ => return,
                }
            }
        };
        let texture_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                // Without add_srgb_suffix() the image we will be working with
                // might not be "gamma correct".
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

            // Bind models storage buffer and issue an indirect indexed draw
            renderpass.set_bind_group(0, &self.bind_group, &[]);
            renderpass.draw_indexed_indirect(&self.indirect_buffer, 0);
        }

        // Submit the command in the queue to execute
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        surface_texture.present();
    }
}

#[derive(Default)]
struct App {
    state: Option<State>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Create window object
        let window = Arc::new(
            event_loop
                .create_window(Window::default_attributes().with_title("Draw Indirect"))
                .unwrap(),
        );

        let state = pollster::block_on(State::new(window.clone()));
        self.state = Some(state);

        window.request_redraw();
        info!("Window created")
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let state = self.state.as_mut().unwrap();
        match event {
            WindowEvent::CloseRequested => {
                info!("Close button pressed: stopping");
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                state.render();
                // Emits a new redraw requested event.
                state.get_window().request_redraw();
            }
            WindowEvent::Resized(size) => {
                // Reconfigures the size of the surface. We do not re-render
                // here as this event is always followed up by redraw request.
                state.resize(size);
            }
            _ => (),
        }
    }
}

fn main() -> anyhow::Result<()> {
    // wgpu uses `log` for all of our logging, so we initialize a logger with the `env_logger` crate.
    //
    // To change the log level, set the `RUST_LOG` environment variable. See the `env_logger`
    // documentation for more information.
    thread_local! {
        static START_TIME: std::time::Instant = std::time::Instant::now();
        static THREAD_NAME: &'static str = std::thread::current().name().unwrap_or("<unnamed>").to_string().leak();
    }
    env_logger::builder()
        .format(|buf, record| {
            use std::io::Write;
            // Timestamp with millisecond precision
            let now = chrono::Local::now();
            write!(
                buf,
                "[{}.{:03}]",
                now.format("%H:%M:%S"),
                now.timestamp_subsec_millis()
            )?;
            write!(buf, "[{}]", THREAD_NAME.with(|name| *name))?;
            // Thread name captured in a thread-local above

            // Preserve env_logger's default level colors
            let style = buf.default_level_style(record.level());
            let level = record.level();

            let module = record.module_path().unwrap_or("<unknown>");

            writeln!(
                buf,
                "[{style}{level:<5}{style:#}][{module}] {}",
                record.args(),
            )
        })
        .init();

    let event_loop = EventLoop::new()?;

    // When the current loop iteration finishes, immediately begin a new
    // iteration regardless of whether or not new events are available to
    // process. Preferred for applications that want to render as fast as
    // possible, like games.
    event_loop.set_control_flow(ControlFlow::Poll);

    // When the current loop iteration finishes, suspend the thread until
    // another event arrives. Helps keeping CPU utilization low if nothing
    // is happening, which is preferred if the application might be idling in
    // the background.
    // event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = App::default();
    event_loop.run_app(&mut app)?;
    Ok(())
}
