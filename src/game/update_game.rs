use std::{
    cell::RefCell,
    collections::HashMap,
    f32,
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
};

use cgmath::{InnerSpace, Matrix, SquareMatrix, Vector3};

use crate::{
    game::{
        engine_command::EngineCommand, update_bone::update_bone, update_bones::update_bones,
        update_position::update_object,
    },
    game_objects::{
        material::Material,
        object::{Object, ObjectType},
        objects::{player::Player, skeleton::create_skeleton},
        parsers::fbx_parser::parse,
        world::World,
    },
    interract::input_state::InputState,
    modules::{load_module::load_module, module::Module},
    network::{
        avatar_updates::AvatarUpdate,
        get_world::get_world,
        user_updates::UserUpdate::{self, SwitchWorld, UpdateAvatarId},
    },
    physics::{
        gravity::apply_gravity,
        movement::{get_camera_movement, get_camera_rotation},
    },
    renderer::{
        buffer_collection::BufferCollection,
        create_rendered_object::create_rendered_object,
        transform::Transform,
        transforms::create_transforms,
        vertex::{Vertex, create_vertices_skinned},
    },
};

pub struct Engine {
    // player
    pub player: Player,

    // world
    pub world_rc: Rc<RefCell<World>>,
    pub engine_command_tx: Sender<EngineCommand>,
    pub engine_command_rx: Receiver<EngineCommand>,
    pub modules: Vec<Module>,

    // fallback model
    fallback_vertices: Vec<(Vec<Vertex>, String)>,
    fallback_bones: HashMap<i64, (usize, Transform, String, i64, usize)>,
    fallback_skeleton: HashMap<String, usize>,
    local_avatar_id: Option<usize>,
    world_loading: bool,

    // networking
    data_thread_tx: Sender<UserUpdate>,
    avatar_thread_rx: Receiver<AvatarUpdate>,
    server_url: String,
}
impl Engine {
    pub fn new(
        data_thread_tx: Sender<UserUpdate>,
        avatar_thread_rx: Receiver<AvatarUpdate>,
        server_url: String,
    ) -> Self {
        let model_parsed = parse("models/fallback.fbx", Transform::zero(), [1.0, 1.0, 1.0]);
        let fallback_vertices = create_vertices_skinned(&model_parsed.vertices);
        let fallback_bones = model_parsed.bones;

        let bone_bindings = vec![("head".to_string(), "head.xModel")];
        let fallback_skeleton = create_skeleton(bone_bindings, &fallback_bones);

        let world_rc = Rc::new(RefCell::new(World::new()));
        let (engine_command_tx, engine_command_rx) = mpsc::channel();

        Self {
            player: Player::default(),
            fallback_vertices,
            fallback_bones,
            fallback_skeleton,
            local_avatar_id: None,
            world_loading: false,
            data_thread_tx,
            avatar_thread_rx,
            world_rc,
            engine_command_tx,
            engine_command_rx,
            modules: Vec::new(),
            server_url,
        }
    }

    pub fn update(
        &mut self,
        input: &InputState,
        frame_time: f32,
        buffer_collection: &mut BufferCollection,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        let updated_camera_rotation = get_camera_rotation(&self.player, &input.mouse, frame_time);
        self.player.camera.rotation.x = updated_camera_rotation.0;
        self.player.camera.rotation.y = updated_camera_rotation.1;

        if input.turn_left {
            self.player.camera.rotation.y += 0.5 * frame_time;
        } else if input.turn_right {
            self.player.camera.rotation.y -= 0.5 * frame_time;
        }

        let forward = Vector3::new(
            (self.player.camera.rotation.y + self.player.camera_offset.rotation.y).cos()
                * (self.player.camera.rotation.x + self.player.camera_offset.rotation.x).cos(),
            (self.player.camera.rotation.x + self.player.camera_offset.rotation.x).sin(),
            (self.player.camera.rotation.y + self.player.camera_offset.rotation.y).sin()
                * (self.player.camera.rotation.x + self.player.camera_offset.rotation.x).cos(),
        )
        .normalize();

        let updated_camera_position =
            get_camera_movement(&mut self.player, input, forward, frame_time);
        self.player.camera.position += updated_camera_position;

        let player_position = [
            self.player.camera.position.x - self.player.camera.rotation.y.cos() * 0.1
                + self.player.camera_offset.position.x,
            self.player.camera.position.y - self.player.height
                + self.player.camera_offset.position.y,
            self.player.camera.position.z - self.player.camera.rotation.y.sin() * 0.1
                + self.player.camera_offset.position.z,
        ];

        apply_gravity(&mut self.player, frame_time);

        for module in self.modules.iter_mut() {
            module.update(frame_time);
        }

        let mut world = self.world_rc.borrow_mut();
        world.player_position = self.player.camera.position;

        let player_rotation = [
            -self.player.camera.rotation.x + self.player.camera_offset.rotation.x,
            -self.player.camera.rotation.y
                + f32::consts::PI / 2.0
                + self.player.camera_offset.rotation.y,
            -self.player.camera.rotation.z + self.player.camera_offset.rotation.z,
        ];

        self.update_local_avatar(
            &world,
            buffer_collection,
            queue,
            player_position,
            player_rotation,
        );

        for object in world.objects.values_mut() {
            if object.needs_update() {
                update_object(object, queue, buffer_collection);
                object.set_needs_update(false);
            }
        }
        drop(world);

        self.process_engine_commands(buffer_collection, device, queue);
        self.refresh_loaded_images(buffer_collection, queue);

        let _ = self
            .data_thread_tx
            .send(UserUpdate::SendUserPosition(Transform {
                position: player_position.into(),
                rotation: player_rotation.into(),
                scale: Vector3::new(1.0, 1.0, 1.0),
            }));

        self.check_avatar_thread(buffer_collection, device, queue);
    }

    fn process_engine_commands(
        &mut self,
        buffer_collection: &mut BufferCollection,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        while let Ok(command) = self.engine_command_rx.try_recv() {
            match command {
                EngineCommand::ConnectWorld(address) => {
                    println!("Module requested world connection: {address}");

                    self.load_world_data(address);
                }
                EngineCommand::LoadWorldData(world) => {
                    println!("Loading world data");

                    self.load_new_world(buffer_collection, device, queue, *world);
                }
            }
        }
    }

    pub fn load_modules(&mut self, modules: Vec<String>) {
        for module_path in modules {
            let module = load_module(
                &module_path,
                self.world_rc.clone(),
                self.engine_command_tx.clone(),
            );
            self.modules.push(module);
        }
    }

    pub fn load_world_data(&mut self, address: u32) {
        self.modules.clear();
        self.world_loading = true;
        self.data_thread_tx
            .send(SwitchWorld(address))
            .expect("Sending world switch to the server failed");
        get_world(
            self.engine_command_tx.clone(),
            self.server_url.clone(),
            address,
        );
    }

    pub fn load_new_world(
        &mut self,
        buffer_collection: &mut BufferCollection,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: World,
    ) {
        self.modules.clear();
        self.local_avatar_id = None;
        while self.avatar_thread_rx.try_recv().is_ok() {}

        buffer_collection.final_matrices.clear();
        buffer_collection.bones.clear();
        buffer_collection.bone_buffers.clear();
        buffer_collection.shader_type.clear();
        buffer_collection.vertex_buffers.clear();
        buffer_collection.uniform_bind_groups.clear();
        buffer_collection.num_vertices.clear();
        buffer_collection.model_uniform_buffers.clear();

        self.set_world(world, buffer_collection, device, queue);
        self.world_loading = false;
        self.data_thread_tx
            .send(UserUpdate::SendReadySignal)
            .expect("Sending world ready signal failed");
    }

    fn refresh_loaded_images(
        &mut self,
        buffer_collection: &mut BufferCollection,
        queue: &wgpu::Queue,
    ) {
        let mut world = self.world_rc.borrow_mut();
        let loaded_images = world.poll_loaded_images();
        for image_name in loaded_images {
            let Some(image) = world.images.get(&image_name) else {
                continue;
            };
            let Some(texture) = buffer_collection.textures.get_mut(&image_name) else {
                println!("Image decoded but no GPU texture exists for image key: {image_name}");
                continue;
            };
            println!("Replacing image: {image_name}");
            texture.replace_image(image, queue);
        }
    }

    pub fn set_world(
        &mut self,
        new_world: World,
        buffer_collection: &mut BufferCollection,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        let modules = new_world.modules.clone();
        *self.world_rc.borrow_mut() = new_world;

        let mut world = self.world_rc.borrow_mut();
        let textures = world.get_textures().clone();
        let images = world.get_images().clone();
        for object_index in 0..world.objects.len() {
            let object = world.objects.get_mut(&object_index).unwrap();
            create_rendered_object(&textures, &images, object, buffer_collection, device, queue);
        }

        //world.clear_images();
        //world.clear_vertices();

        let local_avatar_transform = Transform::new(
            self.player.camera.position - Vector3::new(0.0, 0.2, 0.0),
            Vector3::new(0.0, self.player.camera.rotation.y + f32::consts::PI, 0.0),
            Vector3::new(0.0145, 0.0145, 0.0145),
        );
        let mut local_avatar = self.create_fallback_avatar(local_avatar_transform);
        for texture in [
            "textures/CG_Body_Base_color.png",
            "textures/CG_Hairs_Base_color.png",
            "textures/CG_Dress_Base_color.png",
        ] {
            world.textures.insert(texture.to_string());
        }
        let object_id = world.get_free_object_id();
        create_rendered_object(
            world.get_textures(),
            world.get_images(),
            &mut local_avatar,
            buffer_collection,
            device,
            queue,
        );
        let buffer_bindings = local_avatar.buffer_bindings;
        world.add_object(local_avatar);
        buffer_collection.bones[buffer_bindings.bones][self.fallback_skeleton["head"]]
            .0
            .scale = Vector3::new(0.0, 0.0, 0.0);
        update_bones(&world, object_id, buffer_bindings, buffer_collection, queue);
        self.local_avatar_id = Some(object_id);

        drop(world);

        self.load_modules(modules);
    }

    fn create_fallback_avatar(&self, transform: Transform) -> Object {
        let mut object = Object::create(ObjectType::Mesh, self.fallback_vertices.clone());
        object.set_bones(
            self.fallback_bones.clone(),
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(1.0, 1.0, 1.0),
        );
        object.set_skeleton(self.fallback_skeleton.clone());
        object.set_position(
            transform.position.x,
            transform.position.y,
            transform.position.z,
        );
        object.set_rotation(
            transform.rotation.x,
            transform.rotation.y,
            transform.rotation.z,
        );
        object.set_scale(transform.scale.x, transform.scale.y, transform.scale.z);
        object.add_material(
            Material::from_texture("textures/CG_Body_Base_color.png"),
            "BodyMaterial".to_string(),
        );
        object.add_material(
            Material::from_texture("textures/CG_Hairs_Base_color.png"),
            "HairsMaterial".to_string(),
        );
        object.add_material(
            Material::from_texture("textures/CG_Dress_Base_color.png"),
            "DressMaterial".to_string(),
        );
        object
    }

    fn update_local_avatar(
        &self,
        world: &World,
        buffer_collection: &mut BufferCollection,
        queue: &wgpu::Queue,
        player_position: [f32; 3],
        player_rotation: [f32; 3],
    ) {
        let Some(object_id) = self.local_avatar_id else {
            return;
        };
        let Some(object) = world.objects.get(&object_id) else {
            return;
        };

        buffer_collection.bones[object.buffer_bindings.bones][self.fallback_skeleton["head"]]
            .0
            .rotation = [player_rotation[0], 0.0, player_rotation[2]].into();
        update_bone(
            world,
            object_id,
            object.buffer_bindings,
            self.fallback_skeleton["head"],
            buffer_collection,
            queue,
        );

        let model_mat = create_transforms(
            [
                player_position[0],
                player_position[1] - 0.2,
                player_position[2],
            ],
            [0.0, player_rotation[1], 0.0],
            object.get_scale().into(),
        );
        let normal_mat = (model_mat.invert().unwrap()).transpose();
        let model_ref: &[f32; 16] = model_mat.as_ref();
        let normal_ref: &[f32; 16] = normal_mat.as_ref();
        queue.write_buffer(
            &buffer_collection.model_uniform_buffers[object.buffer_bindings.model_uniform_buffer],
            0,
            bytemuck::cast_slice(model_ref),
        );
        queue.write_buffer(
            &buffer_collection.model_uniform_buffers[object.buffer_bindings.model_uniform_buffer],
            64,
            bytemuck::cast_slice(normal_ref),
        );
    }

    fn check_avatar_thread(
        &mut self,
        buffer_collection: &mut BufferCollection,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        if self.world_loading {
            while self.avatar_thread_rx.try_recv().is_ok() {}
            return;
        }

        if let Ok(avatar_update) = self.avatar_thread_rx.try_recv() {
            match avatar_update {
                AvatarUpdate::RegisterUser(transform, id) => {
                    println!("Registered User Avatar");
                    let mut object =
                        Object::create(ObjectType::Mesh, self.fallback_vertices.clone());

                    object.set_bones(
                        self.fallback_bones.clone(),
                        Vector3::new(0.0, 0.0, 0.0),
                        Vector3::new(0.0, 0.0, 0.0),
                        Vector3::new(1.0, 1.0, 1.0),
                    );
                    object.set_skeleton(self.fallback_skeleton.clone());

                    object.set_position(
                        transform.position.x,
                        transform.position.y - 0.2,
                        transform.position.z,
                    );
                    object.set_rotation(0.0, transform.rotation.y + f32::consts::PI, 0.0);
                    object.set_scale(0.0145, 0.0145, 0.0145);

                    object.add_material(
                        Material::from_texture("textures/CG_Body_Base_color.png"),
                        "BodyMaterial".to_string(),
                    );
                    object.add_material(
                        Material::from_texture("textures/CG_Hairs_Base_color.png"),
                        "HairsMaterial".to_string(),
                    );
                    object.add_material(
                        Material::from_texture("textures/CG_Dress_Base_color.png"),
                        "DressMaterial".to_string(),
                    );

                    let mut world = self.world_rc.borrow_mut();

                    world
                        .textures
                        .insert("textures/CG_Body_Base_color.png".to_string());
                    world
                        .textures
                        .insert("textures/CG_Hairs_Base_color.png".to_string());
                    world
                        .textures
                        .insert("textures/CG_Dress_Base_color.png".to_string());

                    let object_id = world.get_free_object_id();

                    create_rendered_object(
                        world.get_textures(),
                        world.get_images(),
                        &mut object,
                        buffer_collection,
                        device,
                        queue,
                    );

                    buffer_collection.bones[object.buffer_bindings.bones]
                        [self.fallback_skeleton["head"]]
                        .0
                        .rotation = [transform.rotation.x, 0.0, transform.rotation.z].into();

                    let buffer_bindings = object.buffer_bindings;
                    world.add_object(object);
                    update_bones(&world, object_id, buffer_bindings, buffer_collection, queue);

                    self.data_thread_tx
                        .send(UpdateAvatarId(id, object_id))
                        .expect(
                            "Updating the avatar lookup table with the network stack has failed.",
                        );
                }
                AvatarUpdate::SetUserPosition(transform, object_id) => {
                    let world = self.world_rc.borrow();
                    let object = world.get_object(object_id);

                    buffer_collection.bones[object.buffer_bindings.bones]
                        [self.fallback_skeleton["head"]]
                        .0
                        .rotation = [transform.rotation.x, 0.0, transform.rotation.z].into();
                    update_bone(
                        &world,
                        object_id,
                        object.buffer_bindings,
                        self.fallback_skeleton["head"],
                        buffer_collection,
                        queue,
                    );

                    let position = [
                        transform.position.x,
                        transform.position.y - 0.2,
                        transform.position.z,
                    ];
                    let rotation = [0.0, transform.rotation.y + f32::consts::PI, 0.0];

                    let model_mat =
                        create_transforms(position, rotation, object.get_scale().into());
                    let normal_mat = (model_mat.invert().unwrap()).transpose();

                    let model_ref: &[f32; 16] = model_mat.as_ref();
                    let normal_ref: &[f32; 16] = normal_mat.as_ref();

                    queue.write_buffer(
                        &buffer_collection.model_uniform_buffers
                            [object.buffer_bindings.model_uniform_buffer],
                        0,
                        bytemuck::cast_slice(model_ref),
                    );
                    queue.write_buffer(
                        &buffer_collection.model_uniform_buffers
                            [object.buffer_bindings.model_uniform_buffer],
                        64,
                        bytemuck::cast_slice(normal_ref),
                    );
                }
                AvatarUpdate::RemoveUser(object_id) => {
                    let mut world = self.world_rc.borrow_mut();
                    if let Some(object) = world.objects.get(&object_id) {
                        let bindings = object.buffer_bindings;
                        for vertex_count in
                            &mut buffer_collection.num_vertices[bindings.num_vertices]
                        {
                            *vertex_count = 0;
                        }
                    }
                    world.objects.remove(&object_id);
                }
            }
        }
    }
}
