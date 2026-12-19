use std::{
    collections::{HashMap, HashSet},
    println,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use cgmath::Vector3;

use crate::{
    game_objects::{
        material::Material,
        object::{Object, ObjectType},
        parsers::{
            cae_parser::{parse_cae, parse_cae_bytes},
            fbx_parser::{parse, parse_bytes},
            parsed_mesh::ParsedMesh,
        },
        scene::{Scene, load_scene},
    },
    renderer::{transform::Transform, vertex::create_vertices_skinned},
    setup::assets::Assets,
    ui::frame::{DEFAULT_FRAME, create_frame, load_frame},
};

pub const REMOTE_TEXTURE_PREFIX: &str = "remote:";

pub struct SceneCaptureRequest {
    pub key: String,
    pub position: Vector3<f32>,
    pub rotation: Vector3<f32>,
}

pub struct TextureAssignment {
    pub object_id: usize,
    pub texture_key: String,
}

#[derive(Default)]
pub struct RemoteAssets {
    pub cae_files: HashMap<String, Vec<u8>>,
    /// Frame JSON files, keyed by their path in the scene.
    pub frames: HashMap<String, Vec<u8>>,
    pub models: HashMap<String, Vec<u8>>,
    pub textures: HashMap<String, image::DynamicImage>,
}

type ImageLoadRequest = (String, Vec<u8>);
type ImageLoadResult = (String, Result<image::DynamicImage, String>);

fn unknown_image() -> image::DynamicImage {
    let data = Assets::get("textures/missing.png")
        .expect("missing texture must be embedded")
        .data;
    image::load_from_memory(&data).expect("missing texture must be decodable")
}

pub struct World {
    pub objects: HashMap<usize, Object>,
    pub textures: HashSet<String>,
    pub images: HashMap<String, image::DynamicImage>,
    pub player_position: Vector3<f32>,
    pub modules: Vec<String>,
    button_actions: HashMap<usize, String>,
    called_actions: Vec<String>,
    capture_requests: Vec<SceneCaptureRequest>,
    texture_assignments: Vec<TextureAssignment>,
    image_load_tx: Sender<ImageLoadRequest>,
    image_load_rx: Receiver<ImageLoadResult>,
    cameras: Vec<Object>,
}
impl Default for World {
    fn default() -> Self {
        let (image_load_tx, image_load_rx) = mpsc::channel::<ImageLoadRequest>();
        let (image_result_tx, image_result_rx) = mpsc::channel::<ImageLoadResult>();

        let image_load_rx = Arc::new(Mutex::new(image_load_rx));
        let worker_count = thread::available_parallelism()
            .map(|count| count.get().clamp(2, 8))
            .unwrap_or(4);

        for _ in 0..worker_count {
            let image_load_rx = Arc::clone(&image_load_rx);
            let image_result_tx = image_result_tx.clone();

            thread::spawn(move || {
                loop {
                    let request = image_load_rx
                        .lock()
                        .expect("image loader queue was poisoned")
                        .recv();

                    let Ok((name, data)) = request else {
                        break;
                    };

                    let result = image::load_from_memory(&data)
                        .map_err(|error| format!("failed to decode image {name}: {error}"));
                    let resized = result.map(|image| {
                        image.resize_exact(512, 512, image::imageops::FilterType::Triangle)
                    });
                    if image_result_tx.send((name, resized)).is_err() {
                        break;
                    }
                }
            });
        }

        Self {
            objects: HashMap::new(),
            textures: HashSet::new(),
            images: HashMap::new(),
            player_position: Vector3::new(0.0, 0.0, 0.0),
            modules: Vec::new(),
            button_actions: HashMap::new(),
            called_actions: Vec::new(),
            capture_requests: Vec::new(),
            texture_assignments: Vec::new(),
            image_load_tx,
            image_load_rx: image_result_rx,
            cameras: Vec::new(),
        }
    }
}
impl World {
    pub fn new() -> Self {
        let mut default = Self::default();
        // The frame is created by the scene that gets loaded on top of this one.
        match load_scene("worlds/default.json") {
            Ok(scene) => default.add_scene_content(scene, &RemoteAssets::default()),
            Err(_) => println!("Error while loading scene"),
        }
        default
    }

    pub fn add_object(&mut self, object: Object) {
        if object.get_object_type() == ObjectType::Camera {
            self.cameras.push(object);
        } else {
            let free_id = self.get_free_object_id();
            self.objects.insert(free_id, object);
        }
    }
    pub fn add_object_at_index(&mut self, object: Object, index: usize) {
        self.objects.insert(index, object);
    }

    pub fn get_free_object_id(&self) -> usize {
        (0..=self.objects.len())
            .find(|index| !self.objects.contains_key(index))
            .expect("failed to find a free object id")
    }

    pub fn get_object(&self, index: usize) -> &Object {
        self.objects
            .get(&index)
            .expect("Object doesn't exist at this index")
    }
    pub fn get_object_mut(&mut self, index: usize) -> &mut Object {
        self.objects
            .get_mut(&index)
            .expect("Object doesn't exist at this index")
    }
    pub fn get_objects(&self) -> &HashMap<usize, Object> {
        &self.objects
    }

    pub fn register_button_action(&mut self, object_id: usize, action: String) {
        self.button_actions.insert(object_id, action);
    }

    pub fn trigger_action_for_object(&mut self, object_id: usize) {
        if let Some(action) = self.button_actions.get(&object_id).cloned() {
            self.called_actions.push(action);
        }
    }

    pub fn take_called_actions(&mut self) -> Vec<String> {
        std::mem::take(&mut self.called_actions)
    }

    pub fn get_camera(&self, index: usize) -> &Object {
        &self.cameras[index]
    }
    pub fn get_cameras(&self) -> &Vec<Object> {
        &self.cameras
    }

    pub fn get_player_position(&self) -> Vector3<f32> {
        self.player_position
    }

    pub fn get_textures(&self) -> &HashSet<String> {
        &self.textures
    }
    pub fn get_images(&self) -> &HashMap<String, image::DynamicImage> {
        &self.images
    }

    pub fn clear_images(&mut self) {
        self.images.clear();
    }

    pub fn request_scene_capture(&mut self, request: SceneCaptureRequest) {
        self.capture_requests.push(request);
    }

    pub fn assign_texture(&mut self, assignment: TextureAssignment) {
        self.texture_assignments.push(assignment);
    }

    pub fn take_scene_capture_requests(&mut self) -> Vec<SceneCaptureRequest> {
        std::mem::take(&mut self.capture_requests)
    }

    pub fn take_texture_assignments(&mut self) -> Vec<TextureAssignment> {
        std::mem::take(&mut self.texture_assignments)
    }

    pub fn poll_loaded_images(&mut self) -> Vec<String> {
        let mut loaded_images = Vec::new();
        while let Ok((name, result)) = self.image_load_rx.try_recv() {
            match result {
                Ok(image) => {
                    self.images.insert(name.clone(), image);
                    loaded_images.push(name);
                }
                Err(error) => println!("{error}"),
            }
        }
        loaded_images
    }

    pub fn clear_vertices(&mut self) {
        for object in self.objects.values_mut() {
            if !object.has_tag("clickable") {
                object.clear_vertices();
            }
        }
    }

    pub fn load_world(&mut self, path: &str) {
        if path.ends_with(".json") {
            self.load_from_json(path);
        } else if path.ends_with(".cae") {
            self.load_from_cae(path);
        } else {
            println!("Unsupported file type: {}", path);
        }
    }

    fn load_from_cae(&mut self, path: &str) {
        self.load_parsed_cae(parse_cae(path));
    }

    fn load_from_cae_bytes(&mut self, data: &[u8]) {
        self.load_parsed_cae(parse_cae_bytes(data));
    }

    fn load_parsed_cae(
        &mut self,
        objects: (
            Vec<Object>,
            HashMap<String, crate::game_objects::material::Material>,
        ),
    ) {
        for object in objects.0 {
            self.add_object(object);
        }

        for (name, mut material) in objects.1 {
            if let Some(image_data) = material.image_data.take() {
                self.images.insert(name.clone(), unknown_image());
                self.image_load_tx
                    .send((name, image_data))
                    .expect("image loader thread stopped");
            } else if let Some(image) = material.image.take() {
                self.images.insert(name, image);
            }
        }
    }

    fn load_from_json(&mut self, path: &str) {
        if let Ok(scene) = load_scene(path) {
            self.load_from_scene(scene);
        } else {
            println!("Error while loading scene");
        }
    }

    pub fn load_from_scene(&mut self, scene: Scene) {
        self.load_from_scene_with_assets(scene, &RemoteAssets::default());
    }

    pub(crate) fn parse_model(
        reference: &str,
        transform: Transform,
        color: [f32; 3],
        remote: &RemoteAssets,
    ) -> ParsedMesh {
        match remote.models.get(reference) {
            Some(data) => parse_bytes(data, transform, color),
            None => parse(reference, transform, color),
        }
    }

    pub(crate) fn resolve_texture(&mut self, name: &str, remote: &RemoteAssets) -> String {
        if let Some(image) = remote.textures.get(name) {
            let key = format!("{REMOTE_TEXTURE_PREFIX}{name}");
            self.images
                .entry(key.clone())
                .or_insert_with(|| image.clone());
            key
        } else if Assets::get(name).is_some() {
            self.textures.insert(name.to_string());
            name.to_string()
        } else {
            println!("Texture {name} is neither on the server nor embedded, using missing texture");
            "textures/missing.png".to_string()
        }
    }

    pub fn load_from_scene_with_assets(&mut self, scene: Scene, remote: &RemoteAssets) {
        let mut frame_paths = scene.frames.clone();
        if frame_paths.is_empty() {
            frame_paths.push(DEFAULT_FRAME.to_string());
        }

        self.add_scene_content(scene, remote);

        for frame_path in frame_paths {
            let frame = load_frame(&frame_path, remote);
            create_frame(self, &frame, remote);
        }
    }

    fn add_scene_content(&mut self, scene: Scene, remote: &RemoteAssets) {
        self.modules = scene.module_files.clone();

        for cae_file in &scene.cae_files {
            if let Some(data) = remote.cae_files.get(cae_file) {
                self.load_from_cae_bytes(data);
            } else {
                self.load_from_cae(cae_file);
            }
        }

        let mut static_world_object = Object::create(ObjectType::Mesh, Vec::new());

        for scene_object in scene.objects {
            if scene_object.is_static {
                let model_parsed = Self::parse_model(
                    &scene_object.reference,
                    Transform::new(
                        Vector3::new(
                            scene_object.transform.position[0],
                            scene_object.transform.position[1],
                            scene_object.transform.position[2],
                        ),
                        Vector3::new(
                            scene_object.transform.rotation[0].to_radians(),
                            scene_object.transform.rotation[1].to_radians(),
                            scene_object.transform.rotation[2].to_radians(),
                        ),
                        Vector3::new(
                            scene_object.transform.scale[0],
                            scene_object.transform.scale[1],
                            scene_object.transform.scale[2],
                        ),
                    ),
                    scene_object.color,
                    remote,
                );

                let mut vertices = create_vertices_skinned(&model_parsed.vertices);
                for mesh in &mut vertices {
                    if mesh.1 == "default" {
                        mesh.1 = format!(
                            "caevern.material{}",
                            static_world_object.get_materials().len()
                        );
                    }
                }
                let material_name = format!(
                    "caevern.material{}",
                    static_world_object.get_materials().len()
                );
                let texture = self.resolve_texture(&scene_object.texture, remote);
                let mut object_material = Material::from_texture(&texture);
                if !scene_object.displace.is_empty() {
                    let displace = self.resolve_texture(&scene_object.displace, remote);
                    object_material.set_displacement(&displace);
                }
                for material in scene_object.materials {
                    let texture = self.resolve_texture(&material.texture, remote);
                    static_world_object
                        .add_material(Material::from_texture(&texture), material.name);
                }
                static_world_object.add_material(object_material, material_name);
                static_world_object.add_meshes(vertices);
            } else {
                let model_parsed = Self::parse_model(
                    &scene_object.reference,
                    Transform::zero(),
                    scene_object.color,
                    remote,
                );

                let object_type = if scene_object.name == "skybox" {
                    ObjectType::Skybox
                } else {
                    ObjectType::Mesh
                };

                let mut object =
                    Object::create(object_type, create_vertices_skinned(&model_parsed.vertices));
                object.set_name(&scene_object.name);
                for tag in scene_object.tags {
                    object.add_tag(tag);
                }

                object.set_position(
                    scene_object.transform.position[0],
                    scene_object.transform.position[1],
                    scene_object.transform.position[2],
                );
                object.set_rotation(
                    scene_object.transform.rotation[0].to_radians(),
                    scene_object.transform.rotation[1].to_radians(),
                    scene_object.transform.rotation[2].to_radians(),
                );
                object.set_scale(
                    scene_object.transform.scale[0],
                    scene_object.transform.scale[1],
                    scene_object.transform.scale[2],
                );

                if !scene_object.skeleton.is_empty() {
                    let mut skeleton = HashMap::new();
                    for bone_identifier in scene_object.skeleton {
                        for bone in &model_parsed.bones {
                            let filtered: String =
                                bone.1.2.chars().filter(|c| (*c as u32) >= 32).collect();
                            if filtered == bone_identifier.bone_name {
                                skeleton.insert(bone_identifier.body_part, bone.1.0);
                                break;
                            }
                        }
                    }
                    object.set_skeleton(skeleton);
                }
                if !model_parsed.bones.is_empty() {
                    let mut bone_values = model_parsed.bones;

                    if scene_object.render_bones {
                        for bone in bone_values.iter_mut() {
                            let bone_model_parsed = parse(
                                "models/sphere.fbx",
                                Transform::new(
                                    Vector3::new(0.0, 0.0, 0.0),
                                    Vector3::new(0.0, 0.0, 0.0),
                                    Vector3::new(0.001, 0.001, 0.001),
                                ),
                                [1.0, 1.0, 1.0],
                            );
                            let mut bone_object = Object::create(
                                ObjectType::Mesh,
                                create_vertices_skinned(&bone_model_parsed.vertices),
                            );

                            bone_object.set_position(
                                -2.5 + bone.1.1.position.x * 0.01,
                                3.0 + bone.1.1.position.z * 0.01,
                                bone.1.1.position.y * 0.01,
                            );
                            bone_object.set_default_texture("textures/missing.png");
                            bone_object.set_movable(true);

                            let bone_object_id = self.objects.len();
                            bone.1.4 = bone_object_id;

                            self.add_object(bone_object);
                        }
                    }
                    object.set_bones(
                        bone_values,
                        Vector3::new(0.0, 0.0, 0.0),
                        Vector3::new(0.0, 0.0, 0.0),
                        Vector3::new(1.0, 1.0, 1.0),
                    );
                    object.set_object_type(ObjectType::SkinnedMesh);
                }

                for material in scene_object.materials {
                    let texture = self.resolve_texture(&material.texture, remote);
                    object.add_material(Material::from_texture(&texture), material.name);
                }

                let texture = self.resolve_texture(&scene_object.texture, remote);
                object.set_default_texture(&texture);

                self.add_object(object);
            }
        }

        self.add_object(static_world_object);

        let mut spawn = Object::create(ObjectType::Camera, Vec::new());
        spawn.set_position(
            scene.spawn.position[0],
            scene.spawn.position[1],
            scene.spawn.position[2],
        );
        spawn.set_rotation(
            scene.spawn.rotation[0].to_radians(),
            scene.spawn.rotation[1].to_radians(),
            scene.spawn.rotation[2].to_radians(),
        );
        self.add_object(spawn);
    }
}

#[cfg(test)]
mod tests {
    use super::World;

    #[test]
    fn triggered_button_actions_are_queued_until_consumed() {
        let mut world = World::default();
        world.register_button_action(42, "core".to_string());

        world.trigger_action_for_object(42);
        assert_eq!(world.take_called_actions(), vec!["core"]);
        assert!(world.take_called_actions().is_empty());
    }

    #[test]
    fn unknown_button_objects_do_not_queue_actions() {
        let mut world = World::default();
        world.trigger_action_for_object(42);

        assert!(world.take_called_actions().is_empty());
    }
}
