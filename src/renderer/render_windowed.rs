use cgmath::*;
use std::collections::HashMap;

use std::sync::Arc;
use winit::window::Window;

use crate::ALLOCATOR;
use crate::game::update_bones::update_bones;
use crate::game::update_game::Engine;
use crate::game_objects::object::ObjectType;
use crate::interract::{input_state::InputState, raycast::raycast_grab};
use crate::renderer::buffer_collection::BufferCollection;
use crate::renderer::buffers::bind_group_layout::create_bind_group_layout;
use crate::renderer::buffers::uniform_buffers::{
    create_fragment_uniform_buffer, create_vertex_uniform_buffer,
};

use crate::renderer::default_elements::register_default_textures;
use crate::renderer::pipelines::displacement_default::create_pipeline;
use crate::renderer::render_scene::render_scene;
use crate::renderer::textures::texture_object::TextureObject;
use crate::renderer::vertex::Vertex;
use crate::renderer::{init_wgpu, transforms, vertex};
use crate::setup::font_character::FontCharacter;
use crate::setup::fonts::load_font_uvs;

pub struct RendererWindowed<'window> {
    pub init: init_wgpu::InitWgpu<'window>,
    pub buffer_collection: BufferCollection,

    pipeline_displacement: wgpu::RenderPipeline,
    pipeline_displacement_bones: wgpu::RenderPipeline,

    capture_pipeline_displacement: wgpu::RenderPipeline,
    capture_pipeline_displacement_bones: wgpu::RenderPipeline,

    frame: usize,
}

const CAPTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
impl<'window> RendererWindowed<'window> {
    pub async fn new(window: &Arc<dyn Window>) -> Self {
        let init = init_wgpu::InitWgpu::init_wgpu(window).await;

        let uniform_bind_group_layout: wgpu::BindGroupLayout =
            create_bind_group_layout(&init.device);

        let pipeline_layout = init
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Render Pipeline Layout"),
                bind_group_layouts: &[Some(&uniform_bind_group_layout)],
                immediate_size: 0,
            });

        let shader_displacement = init
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Shader"),
                source: wgpu::ShaderSource::Wgsl(
                    include_str!("../shaders/displacement.wgsl").into(),
                ),
            });

        let pipeline_displacement = create_pipeline(
            &init.device,
            &pipeline_layout,
            &shader_displacement,
            init.config.format,
        );

        let shader_displacement_bones =
            init.device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Shader"),
                    source: wgpu::ShaderSource::Wgsl(
                        include_str!("../shaders/displacement_bones.wgsl").into(),
                    ),
                });

        let pipeline_displacement_bones = create_pipeline(
            &init.device,
            &pipeline_layout,
            &shader_displacement_bones,
            init.config.format,
        );

        let capture_pipeline_displacement = create_pipeline(
            &init.device,
            &pipeline_layout,
            &shader_displacement,
            CAPTURE_FORMAT,
        );
        let capture_pipeline_displacement_bones = create_pipeline(
            &init.device,
            &pipeline_layout,
            &shader_displacement_bones,
            CAPTURE_FORMAT,
        );

        let vertex_uniform_buffer = create_vertex_uniform_buffer(&init.device);
        let fragment_uniform_buffer = create_fragment_uniform_buffer(&init.device);

        let model_mat =
            transforms::create_transforms([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let normal_mat = (model_mat.invert().unwrap()).transpose();

        let model_ref: &[f32; 16] = model_mat.as_ref();
        let normal_ref: &[f32; 16] = normal_mat.as_ref();
        init.queue
            .write_buffer(&vertex_uniform_buffer, 0, bytemuck::cast_slice(model_ref));
        init.queue.write_buffer(
            &vertex_uniform_buffer,
            128,
            bytemuck::cast_slice(normal_ref),
        );

        let mut textures: HashMap<String, TextureObject> = HashMap::new();
        register_default_textures(&mut textures, &init.device);

        let mut font_maps: HashMap<String, HashMap<String, FontCharacter>> = HashMap::new();

        font_maps.insert(
            "NotoSansJP".to_string(),
            load_font_uvs("fonts/NotoSansJP.ttf"),
        );

        let buffer_collection = BufferCollection {
            textures,
            font_maps,

            final_matrices: Vec::new(),

            bones: Vec::new(),
            bone_buffers: Vec::new(),

            shader_type: Vec::new(),

            vertex_buffers: Vec::new(),
            uniform_bind_groups: Vec::new(),
            num_vertices: Vec::new(),

            model_uniform_buffers: Vec::new(),

            uniform_bind_group_layout,
            vertex_uniform_buffer,
            fragment_uniform_buffer,
        };

        Self {
            init,
            buffer_collection,

            pipeline_displacement,
            pipeline_displacement_bones,

            capture_pipeline_displacement,
            capture_pipeline_displacement_bones,

            frame: 0,
        }
    }

    pub fn resize(&mut self, new_size: winit::dpi::PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.init.instance.poll_all(true);
            self.init.size = new_size;
            self.init.config.width = new_size.width;
            self.init.config.height = new_size.height;
            self.init
                .surface
                .configure(&self.init.device, &self.init.config);
        }
    }

    pub fn update(
        &mut self,
        frame_time: f32,
        menu_tablet_state: usize,
        engine: &mut Engine,
        input: &InputState,
    ) {
        let mut world = engine.world_rc.borrow_mut();

        let player = &engine.player;
        let forward = player.camera_forward();
        let camera_yaw = player.camera_yaw();
        let camera_pitch = player.camera_pitch();

        if menu_tablet_state == 2 {
            for object_index in 0..world.get_objects().len() {
                let object = world.get_object(object_index);
                let object_type = object.get_object_type();
                if object_type == ObjectType::TabletMenu {
                    let model_mat = transforms::create_transforms(
                        [
                            player.camera.position.x + forward.x,
                            player.camera.position.y + forward.y,
                            player.camera.position.z + forward.z,
                        ],
                        player.facing_object_rotation(),
                        [1.0, 1.0, 1.0],
                    );
                    let normal_mat = (model_mat.invert().unwrap()).transpose();

                    let model_ref: &[f32; 16] = model_mat.as_ref();
                    let normal_ref: &[f32; 16] = normal_mat.as_ref();

                    self.init.queue.write_buffer(
                        &self.buffer_collection.model_uniform_buffers
                            [object.buffer_bindings.model_uniform_buffer],
                        0,
                        bytemuck::cast_slice(model_ref),
                    );
                    self.init.queue.write_buffer(
                        &self.buffer_collection.model_uniform_buffers
                            [object.buffer_bindings.model_uniform_buffer],
                        64,
                        bytemuck::cast_slice(normal_ref),
                    );

                    if let Some(canvas) = &object.canvas {
                        for child in canvas.children.iter() {
                            let child_id = child.get_id();
                            let child_object = world.get_object(child_id);

                            self.init.queue.write_buffer(
                                &self.buffer_collection.model_uniform_buffers
                                    [child_object.buffer_bindings.model_uniform_buffer],
                                0,
                                bytemuck::cast_slice(model_ref),
                            );
                            self.init.queue.write_buffer(
                                &self.buffer_collection.model_uniform_buffers
                                    [child_object.buffer_bindings.model_uniform_buffer],
                                64,
                                bytemuck::cast_slice(normal_ref),
                            );
                        }
                    }
                }
            }
        } else if menu_tablet_state == 3 {
            for object_index in 0..world.get_objects().len() {
                let object = world.get_object(object_index);
                let object_type = object.get_object_type();
                if object_type == ObjectType::TabletMenu {
                    let model_mat = transforms::create_transforms(
                        [0.0, -10.0, 0.0],
                        player.facing_object_rotation(),
                        [1.0, 1.0, 1.0],
                    );
                    let normal_mat = (model_mat.invert().unwrap()).transpose();

                    let model_ref: &[f32; 16] = model_mat.as_ref();
                    let normal_ref: &[f32; 16] = normal_mat.as_ref();

                    self.init.queue.write_buffer(
                        &self.buffer_collection.model_uniform_buffers
                            [object.buffer_bindings.model_uniform_buffer],
                        0,
                        bytemuck::cast_slice(model_ref),
                    );
                    self.init.queue.write_buffer(
                        &self.buffer_collection.model_uniform_buffers
                            [object.buffer_bindings.model_uniform_buffer],
                        64,
                        bytemuck::cast_slice(normal_ref),
                    );

                    if let Some(canvas) = &object.canvas {
                        for child in canvas.children.iter() {
                            let child_id = child.get_id();
                            let child_object = world.get_object(child_id);

                            self.init.queue.write_buffer(
                                &self.buffer_collection.model_uniform_buffers
                                    [child_object.buffer_bindings.model_uniform_buffer],
                                0,
                                bytemuck::cast_slice(model_ref),
                            );
                            self.init.queue.write_buffer(
                                &self.buffer_collection.model_uniform_buffers
                                    [child_object.buffer_bindings.model_uniform_buffer],
                                64,
                                bytemuck::cast_slice(normal_ref),
                            );
                        }
                    }
                }
            }
        }

        for object_index in 0..world.get_objects().len() {
            let object = world.get_object(object_index);
            let object_type = object.get_object_type();
            if object_type == ObjectType::Skybox {
                let model_mat = transforms::create_transforms(
                    [
                        player.camera.position.x,
                        player.camera.position.y,
                        player.camera.position.z,
                    ],
                    [0.0, 0.0, 0.0],
                    [1.0, 1.0, 1.0],
                );
                let normal_mat = (model_mat.invert().unwrap()).transpose();

                let model_ref: &[f32; 16] = model_mat.as_ref();
                let normal_ref: &[f32; 16] = normal_mat.as_ref();
                let eye_position: &[f32; 3] = &player.camera.position.into();
                self.init.queue.write_buffer(
                    &self.buffer_collection.fragment_uniform_buffer,
                    16,
                    bytemuck::cast_slice(eye_position),
                );
                self.init.queue.write_buffer(
                    &self.buffer_collection.model_uniform_buffers
                        [object.buffer_bindings.model_uniform_buffer],
                    0,
                    bytemuck::cast_slice(model_ref),
                );
                self.init.queue.write_buffer(
                    &self.buffer_collection.model_uniform_buffers
                        [object.buffer_bindings.model_uniform_buffer],
                    64,
                    bytemuck::cast_slice(normal_ref),
                );
            } else if object_type == ObjectType::SkinnedMesh {
                /*if self.frame < 60 {
                    let skeleton = object.get_skeleton();
                    self.buffer_collection.bones[object.buffer_bindings.bones][skeleton["neck"]]
                        .0
                        .scale = [0.0, 0.0, 0.0].into();
                    update_bone(
                        &world,
                        object_index,
                        object.buffer_bindings,
                        skeleton["head"],
                        &mut self.buffer_collection,
                        &self.init.queue,
                    );
                }*/

                let position = [
                    object.get_position().x + player.camera.position.x - camera_yaw.cos() * 0.1,
                    object.get_position().y + player.camera.position.y,
                    object.get_position().z + player.camera.position.z - camera_yaw.sin() * 0.1,
                ];
                let rotation = [
                    object.get_rotation().x,
                    object.get_rotation().y - camera_yaw + std::f32::consts::FRAC_PI_2,
                    object.get_rotation().z,
                ];

                let model_mat =
                    transforms::create_transforms(position, rotation, object.get_scale().into());
                let normal_mat = (model_mat.invert().unwrap()).transpose();

                let model_ref: &[f32; 16] = model_mat.as_ref();
                let normal_ref: &[f32; 16] = normal_mat.as_ref();

                self.init.queue.write_buffer(
                    &self.buffer_collection.model_uniform_buffers
                        [object.buffer_bindings.model_uniform_buffer],
                    0,
                    bytemuck::cast_slice(model_ref),
                );
                self.init.queue.write_buffer(
                    &self.buffer_collection.model_uniform_buffers
                        [object.buffer_bindings.model_uniform_buffer],
                    64,
                    bytemuck::cast_slice(normal_ref),
                );
            }
        }

        if self.frame % 20 == 1 {
            for object_index in 0..world.get_objects().len() {
                let object = world.get_object(object_index);
                if object.get_object_type() == ObjectType::SkinnedMesh {
                    update_bones(
                        &world,
                        object_index,
                        object.buffer_bindings,
                        &mut self.buffer_collection,
                        &self.init.queue,
                    );
                }
            }
        }

        // update skybox positions
        if self.frame.is_multiple_of(10) {
            let grabbable_object_index =
                raycast_grab(world.get_objects(), player.camera.position, forward, 5);

            if grabbable_object_index > 0 {
                let grabbable_object = world.get_object_mut(grabbable_object_index);
                let y_rotation = grabbable_object.get_rotation().y;
                grabbable_object.set_rotation_y(y_rotation + 0.1);
                let model_mat = transforms::create_transforms(
                    [0.0, 0.0, 0.0],
                    [0.0, y_rotation + 0.1, 0.0],
                    [1.0, 1.0, 1.0],
                );
                let normal_mat = (model_mat.invert().unwrap()).transpose();

                let model_ref: &[f32; 16] = model_mat.as_ref();
                let normal_ref: &[f32; 16] = normal_mat.as_ref();
                let eye_position: &[f32; 3] = &player.camera.position.into();
                self.init.queue.write_buffer(
                    &self.buffer_collection.fragment_uniform_buffer,
                    16,
                    bytemuck::cast_slice(eye_position),
                );
                self.init.queue.write_buffer(
                    &self.buffer_collection.model_uniform_buffers
                        [grabbable_object.buffer_bindings.model_uniform_buffer],
                    0,
                    bytemuck::cast_slice(model_ref),
                );
                self.init.queue.write_buffer(
                    &self.buffer_collection.model_uniform_buffers
                        [grabbable_object.buffer_bindings.model_uniform_buffer],
                    64,
                    bytemuck::cast_slice(normal_ref),
                );
            }
        }

        let up_direction = cgmath::Vector3::unit_y();
        let camera_position = Point3 {
            x: player.camera.position.x,
            y: player.camera.position.y,
            z: player.camera.position.z,
        };
        let (view_mat, project_mat, _) = transforms::create_view_rotation(
            camera_position,
            camera_yaw,
            camera_pitch,
            up_direction,
            self.init.config.width as f32 / self.init.config.height as f32,
        );

        let view_project_mat = project_mat * view_mat;
        let view_projection_ref: &[f32; 16] = view_project_mat.as_ref();

        self.init.queue.write_buffer(
            &self.buffer_collection.vertex_uniform_buffer,
            64,
            bytemuck::cast_slice(view_projection_ref),
        );

        // update ingame fps label when menu tablet is enabled
        if menu_tablet_state == 1 && self.frame.is_multiple_of(60) {
            for object in world.get_objects().values() {
                if let Some(canvas) = &object.canvas {
                    for child in &canvas.children {
                        if !child.needs_update() {
                            continue;
                        }
                        let child_id = child.get_id();
                        let child_object = world.get_object(child_id);

                        let text_placeholder = child.get_text_placeholder();

                        let text_formatted = &text_placeholder.replace(
                            "[RAM]",
                            &format!("{:.2} MB", ALLOCATOR.allocated() as f32 / 1000000.0),
                        );
                        let text_formatted = &text_formatted
                            .replace("[FPS]", &format!("{}", (1.0 / frame_time).round()));
                        let text_formatted = &text_formatted.replace(
                            "[CLOCK]",
                            &chrono::Local::now().format("%H:%M:%S").to_string(),
                        );

                        let meshes = child.get_meshes_from_text(text_formatted);

                        let meshes_created = vertex::create_vertices(&meshes);
                        for (vertices, _) in meshes_created {
                            self.buffer_collection.num_vertices
                                [child_object.buffer_bindings.num_vertices] =
                                vec![vertices.len() as u32];
                            let vertex_buffer =
                                self.init.device.create_buffer(&wgpu::BufferDescriptor {
                                    label: Some("Vertex Buffer"),
                                    size: (size_of::<Vertex>() * vertices.len()) as u64,
                                    usage: wgpu::BufferUsages::VERTEX
                                        | wgpu::BufferUsages::COPY_DST,
                                    mapped_at_creation: false,
                                });
                            self.buffer_collection.vertex_buffers
                                [child_object.buffer_bindings.vertex_buffer] = vec![vertex_buffer];
                            self.init.queue.write_buffer(
                                &self.buffer_collection.vertex_buffers
                                    [child_object.buffer_bindings.vertex_buffer][0],
                                0,
                                bytemuck::cast_slice(&vertices),
                            );
                        }
                    }
                }
            }
        }

        if input.left_click {
            println!(
                "Desktop click at ({}, {}), menu state {}",
                input.cursor_position.x, input.cursor_position.y, menu_tablet_state
            );
        }
        if input.left_click && (menu_tablet_state == 1 || menu_tablet_state == 2) {
            let (_, _, view_projection) = transforms::create_view_rotation(
                Point3::from_vec(player.camera.position),
                camera_yaw,
                camera_pitch,
                Vector3::unit_y(),
                self.init.config.width as f32 / self.init.config.height as f32,
            );
            let tablet_model = transforms::create_transforms(
                [
                    player.camera.position.x + forward.x,
                    player.camera.position.y + forward.y,
                    player.camera.position.z + forward.z,
                ],
                player.facing_object_rotation(),
                [1.0, 1.0, 1.0],
            );
            let mut clicked = None;
            for (object_id, object) in world.objects.iter() {
                let has_clickable = object.has_tag("clickable");
                if !has_clickable {
                    continue;
                }
                let vertex_count: usize = object
                    .get_vertices()
                    .iter()
                    .map(|(vertices, _)| vertices.len())
                    .sum();
                if vertex_count == 0 {
                    continue;
                }
                let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for (vertices, _) in object.get_vertices() {
                    for vertex in vertices {
                        let clip = view_projection * tablet_model * Vector4::from(vertex.position);
                        let clip_w = clip.w.abs().max(f32::EPSILON);
                        let screen_x =
                            (clip.x / clip_w + 1.0) * 0.5 * self.init.config.width as f32;
                        let screen_y =
                            (1.0 - clip.y / clip_w) * 0.5 * self.init.config.height as f32;
                        bounds[0] = bounds[0].min(screen_x);
                        bounds[1] = bounds[1].min(screen_y);
                        bounds[2] = bounds[2].max(screen_x);
                        bounds[3] = bounds[3].max(screen_y);
                    }
                }
                if input.cursor_position.x >= bounds[0]
                    && input.cursor_position.x <= bounds[2]
                    && input.cursor_position.y >= bounds[1]
                    && input.cursor_position.y <= bounds[3]
                {
                    clicked = Some(*object_id);
                    break;
                }
            }
            if let Some(object_id) = clicked {
                println!("Clicked object {object_id}");
            }
        }

        self.frame += 1;
    }

    fn process_capture_requests(&mut self, engine: &mut Engine) {
        let (requests, assignments) = {
            let mut world = engine.world_rc.borrow_mut();
            (
                world.take_scene_capture_requests(),
                world.take_texture_assignments(),
            )
        };
        if requests.is_empty() && assignments.is_empty() {
            return;
        }

        let mut encoder =
            self.init
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Scene Capture Encoder"),
                });
        let mut captured = Vec::new();

        for request in requests {
            let target = self.init.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Module Scene Capture"),
                size: wgpu::Extent3d {
                    width: 512,
                    height: 512,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: CAPTURE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let depth = self.init.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Module Scene Capture Depth"),
                size: wgpu::Extent3d {
                    width: 512,
                    height: 512,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth24Plus,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });

            let (_, _, view_projection) = transforms::create_view_rotation(
                Point3::from_vec(request.position),
                request.rotation.y,
                request.rotation.x,
                Vector3::unit_y(),
                1.0,
            );
            let view_projection_ref: &[f32; 16] = view_projection.as_ref();
            self.init.queue.write_buffer(
                &self.buffer_collection.vertex_uniform_buffer,
                64,
                bytemuck::cast_slice(view_projection_ref),
            );

            let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
            let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
            render_scene(
                &mut encoder,
                &target_view,
                &depth_view,
                &self.buffer_collection,
                &self.capture_pipeline_displacement,
                &self.capture_pipeline_displacement_bones,
            );
            captured.push((
                request.key,
                TextureObject::from_render_target(target, 512, 512),
            ));
        }

        if !captured.is_empty() {
            self.init.queue.submit(Some(encoder.finish()));
            for (key, texture) in captured {
                self.buffer_collection.textures.insert(key, texture);
            }
        }

        if assignments.is_empty() {
            return;
        }

        let mut copy_encoder =
            self.init
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Module Texture Assignment Encoder"),
                });
        let world = engine.world_rc.borrow();
        for assignment in assignments {
            let Some(object) = world.objects.get(&assignment.object_id) else {
                eprintln!("Unknown object id: {}", assignment.object_id);
                continue;
            };
            let Some(target_key) = object
                .get_materials()
                .get("default")
                .map(|material| material.get_texture().to_string())
            else {
                eprintln!("Object {} has no default material", assignment.object_id);
                continue;
            };
            if target_key == assignment.texture_key {
                continue;
            }

            let Some(target) = self.buffer_collection.textures.remove(&target_key) else {
                eprintln!("Object texture is not registered: {target_key}");
                continue;
            };
            let extent = target.texture_size;
            let Some(source) = self.buffer_collection.textures.get(&assignment.texture_key) else {
                eprintln!("Unknown module texture key: {}", assignment.texture_key);
                self.buffer_collection.textures.insert(target_key, target);
                continue;
            };
            if source.texture_size != extent {
                eprintln!(
                    "Cannot assign {} to {}: texture sizes differ",
                    assignment.texture_key, target_key
                );
                self.buffer_collection.textures.insert(target_key, target);
                continue;
            }
            copy_encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &source.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &target.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                extent,
            );
            self.buffer_collection.textures.insert(target_key, target);
        }
        self.init.queue.submit(Some(copy_encoder.finish()));
    }

    pub fn render(&mut self, depth_texture: &wgpu::Texture, engine: &mut Engine) -> Result<(), ()> {
        self.process_capture_requests(engine);

        let (_, _, view_projection) = transforms::create_view_rotation(
            Point3::from_vec(engine.player.camera.position),
            engine.player.camera_yaw(),
            engine.player.camera_pitch(),
            Vector3::unit_y(),
            self.init.config.width as f32 / self.init.config.height as f32,
        );
        let view_projection_ref: &[f32; 16] = view_projection.as_ref();
        self.init.queue.write_buffer(
            &self.buffer_collection.vertex_uniform_buffer,
            64,
            bytemuck::cast_slice(view_projection_ref),
        );

        let output = match self.init.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,

            wgpu::CurrentSurfaceTexture::Outdated => {
                self.init
                    .surface
                    .configure(&self.init.device, &self.init.config);
                return Ok(());
            }

            wgpu::CurrentSurfaceTexture::Lost => {
                return Ok(());
            }

            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                return Ok(());
            }
        };

        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder =
            self.init
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Window Render Encoder"),
                });

        render_scene(
            &mut encoder,
            &view,
            &depth_view,
            &self.buffer_collection,
            &self.pipeline_displacement,
            &self.pipeline_displacement_bones,
        );

        self.init.queue.submit(Some(encoder.finish()));
        self.init.queue.present(output);

        Ok(())
    }
}
