use crate::assets::{Assets, Vertex};
use anyhow::{ensure, Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use mcrust::{
    physics::Player,
    world::{ChunkPos, World},
};
use std::{collections::HashMap, path::Path, sync::Arc};
use wgpu::util::DeviceExt;
use winit::{dpi::PhysicalSize, window::Window};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Camera {
    view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    fog: [f32; 4],
    settings: [f32; 4],
}
struct Mesh {
    buffer: wgpu::Buffer,
    count: u32,
}
pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    atlas_texture: wgpu::Texture,
    hand_uniform: wgpu::Buffer,
    hand_bind: wgpu::BindGroup,
    entity_mesh: Option<Mesh>,
    hand_mesh: Option<Mesh>,
    depth: wgpu::TextureView,
    meshes: HashMap<ChunkPos, Mesh>,
    pub gui: egui_wgpu::Renderer,
    pub adapter_name: String,
    pub atlas_id: egui::TextureId,
    pub fov: f32,
    pub distance: i32,
    pub saturation: f32,
}
impl Renderer {
    pub async fn new(window: Arc<Window>, assets: &Assets) -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let surface = instance.create_surface(window.clone())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .context("No Vulkan GPU found. Install a graphics driver with Vulkan support.")?;
        let info = adapter.get_info();
        ensure!(
            info.backend == wgpu::Backend::Vulkan,
            "Renderer must use Vulkan"
        );
        println!("Graphics: Vulkan / {}", info.name);
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Mcrust Vulkan device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                },
                None,
            )
            .await?;
        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .context("No sRGB Vulkan surface format")?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        ensure!(
            caps.usages.contains(config.usage),
            "Vulkan surface lacks screenshot copy support"
        );
        surface.configure(&device, &config);
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Camera"),
            contents: bytemuck::bytes_of(&Camera::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Original 1.8.9 texture atlas"),
            size: wgpu::Extent3d {
                width: assets.atlas.width(),
                height: assets.atlas.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            assets.atlas.as_raw(),
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(assets.atlas.width() * 4),
                rows_per_image: Some(assets.atlas.height()),
            },
            texture.size(),
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Minecraft nearest sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Terrain bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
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
            ],
        });
        let atlas_view = texture.create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Terrain"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let hand_uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("First-person camera"),
            contents: bytemuck::bytes_of(&Camera::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let hand_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("First-person bindings"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: hand_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Vulkan terrain shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("terrain.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Terrain pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Terrain pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x3],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
        });
        let depth = depth(&device, &config);
        let mut gui = egui_wgpu::Renderer::new(&device, format, None, 1);
        let atlas_id = gui.register_native_texture(&device, &atlas_view, wgpu::FilterMode::Nearest);
        Ok(Self {
            device,
            queue,
            surface,
            config,
            pipeline,
            bind,
            uniform,
            atlas_texture: texture,
            hand_uniform,
            hand_bind,
            entity_mesh: None,
            hand_mesh: None,
            depth,
            meshes: HashMap::new(),
            gui,
            adapter_name: info.name,
            atlas_id,
            fov: 70.0,
            distance: 8,
            saturation: 1.0,
        })
    }
    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        self.depth = depth(&self.device, &self.config);
    }
    pub fn clear(&mut self) {
        self.meshes.clear();
    }
    pub fn prepare(&mut self, world: &mut World, assets: &Assets, player: &Player) {
        let eye = player.eye().as_vec3();
        let view = Mat4::look_to_rh(eye, player.direction().as_vec3(), Vec3::Y);
        let proj = Mat4::perspective_rh(
            self.fov.to_radians(),
            self.config.width as f32 / self.config.height as f32,
            0.05,
            512.0,
        );
        let camera = Camera {
            view_projection: (proj * view).to_cols_array_2d(),
            eye: [eye.x, eye.y, eye.z, 1.0],
            fog: [0.5, 0.7, 1.0, self.distance as f32 * 16.0],
            settings: [self.saturation, 0.0, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&camera));
        let center = (
            (player.position.x as i32).div_euclid(16),
            (player.position.z as i32).div_euclid(16),
        );
        let mut dirty = world.dirty.iter().copied().collect::<Vec<_>>();
        dirty.sort_by_key(|(x, z)| (x - center.0).abs() + (z - center.1).abs());
        for pos in dirty.into_iter().take(6) {
            world.dirty.remove(&pos);
            let vertices = assets.mesh(world, pos);
            if vertices.is_empty() {
                self.meshes.remove(&pos);
                continue;
            }
            let buffer = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Chunk mesh"),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            self.meshes.insert(
                pos,
                Mesh {
                    buffer,
                    count: vertices.len() as u32,
                },
            );
        }
    }
    pub fn render(
        &mut self,
        paint: &[egui::ClippedPrimitive],
        output: &egui::TexturesDelta,
        ppp: f32,
        player: &Player,
        screenshot: Option<&Path>,
    ) -> Result<bool> {
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for (id, delta) in &output.set {
            self.gui
                .update_texture(&self.device, &self.queue, *id, delta);
        }
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: ppp,
        };
        let extra =
            self.gui
                .update_buffers(&self.device, &self.queue, &mut encoder, paint, &screen);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("World"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.21404114,
                            g: 0.44798842,
                            b: 1.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            let cx = (player.position.x / 16.0).floor() as i32;
            let cz = (player.position.z / 16.0).floor() as i32;
            for (&(x, z), mesh) in &self.meshes {
                if (x - cx).abs() > self.distance || (z - cz).abs() > self.distance {
                    continue;
                }
                pass.set_vertex_buffer(0, mesh.buffer.slice(..));
                pass.draw(0..mesh.count, 0..1);
            }
            if let Some(mesh) = &self.entity_mesh {
                pass.set_vertex_buffer(0, mesh.buffer.slice(..));
                pass.draw(0..mesh.count, 0..1);
            }
        }
        if let Some(mesh) = &self.hand_mesh {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("First person"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.hand_bind, &[]);
            pass.set_vertex_buffer(0, mesh.buffer.slice(..));
            pass.draw(0..mesh.count, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GUI"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.gui.render(&mut pass, paint, &screen);
        }
        let readback = if screenshot.is_some() {
            let stride = (self.config.width * 4).div_ceil(256) * 256;
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Screenshot"),
                size: stride as u64 * self.config.height as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                frame.texture.as_image_copy(),
                wgpu::ImageCopyBuffer {
                    buffer: &buffer,
                    layout: wgpu::ImageDataLayout {
                        offset: 0,
                        bytes_per_row: Some(stride),
                        rows_per_image: Some(self.config.height),
                    },
                },
                wgpu::Extent3d {
                    width: self.config.width,
                    height: self.config.height,
                    depth_or_array_layers: 1,
                },
            );
            Some((buffer, stride))
        } else {
            None
        };
        self.queue
            .submit(extra.into_iter().chain([encoder.finish()]));
        if let (Some(path), Some((buffer, stride))) = (screenshot, readback) {
            let (tx, rx) = std::sync::mpsc::channel();
            buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            self.device.poll(wgpu::Maintain::Wait);
            rx.recv()??;
            let data = buffer.slice(..).get_mapped_range();
            let mut pixels =
                Vec::with_capacity((self.config.width * self.config.height * 4) as usize);
            for row in data.chunks(stride as usize) {
                pixels.extend_from_slice(&row[..(self.config.width * 4) as usize]);
            }
            if matches!(
                self.config.format,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
            ) {
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            image::save_buffer(
                path,
                &pixels,
                self.config.width,
                self.config.height,
                image::ColorType::Rgba8,
            )?;
            println!("Saved Vulkan screenshot: {}", path.display());
            drop(data);
            buffer.unmap();
        }
        frame.present();
        for id in &output.free {
            self.gui.free_texture(id);
        }
        Ok(true)
    }
    pub fn prepare_entities(
        &mut self,
        assets: &Assets,
        models: &crate::entity_models::Models,
        entities: &mcrust::entity::Entities,
        view: &SceneView,
    ) {
        let vertices = models.scene(assets, entities, view.skins, view.alpha, view.yaw);
        self.entity_mesh = self.dynamic_mesh(&vertices, "Entities");
        if view.hand {
            let vertices = models.hand(assets, view.swing, view.held, &view.skin, view.equip);
            self.hand_mesh = self.dynamic_mesh(&vertices, "Main hand");
        } else {
            self.hand_mesh = None;
        }
        let proj = Mat4::perspective_rh(
            70_f32.to_radians(),
            self.config.width as f32 / self.config.height as f32,
            0.05,
            10.0,
        );
        let camera = Camera {
            view_projection: proj.to_cols_array_2d(),
            eye: [0.; 4],
            fog: [0., 0., 0., 100000.],
            settings: [self.saturation, 0., 0., 0.],
        };
        self.queue
            .write_buffer(&self.hand_uniform, 0, bytemuck::bytes_of(&camera));
    }
    pub fn upload_skin(&self, upload: &mcrust::skin::Upload) {
        self.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: upload.slot % 32 * 64,
                    y: 1536 + upload.slot / 32 * 64,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            upload.image.as_raw(),
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(256),
                rows_per_image: Some(64),
            },
            wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
        );
    }
    fn dynamic_mesh(&self, vertices: &[Vertex], label: &str) -> Option<Mesh> {
        if vertices.is_empty() {
            None
        } else {
            Some(Mesh {
                buffer: self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some(label),
                        contents: bytemuck::cast_slice(vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                count: vertices.len() as u32,
            })
        }
    }
}
pub struct SceneView<'a> {
    pub alpha: f32,
    pub yaw: f32,
    pub hand: bool,
    pub swing: f32,
    pub held: Option<(u16, u16)>,
    pub equip: f32,
    pub skin: mcrust::skin::Skin,
    pub skins: &'a mcrust::skin::Skins,
}
fn depth(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Depth"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}
