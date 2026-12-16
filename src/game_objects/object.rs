use std::collections::HashMap;

use cgmath::Vector3;

use crate::{
    game_objects::{material::Material, world::World},
    renderer::{buffer_bindings::BufferBindings, transform::Transform, vertex::Vertex},
    ui::canvas::Canvas,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectType {
    Bone,
    Cube,
    Camera,
    Sphere,
    Mesh,
    StaticMesh,
    SkinnedMesh,
    Skybox,
    Grabbable,
    TabletMenu,
    TabletMenuButton,
}

fn new_bone_vec(amount: usize) -> Vec<(Transform, Transform, i64, usize)> {
    let mut bones = Vec::new();
    for _ in 0..amount {
        bones.push((Transform::zero(), Transform::zero(), -1, 0));
    }
    bones
}

pub struct Object {
    object_type: ObjectType,
    transform: Transform,
    vertices: Vec<(Vec<Vertex>, String)>,
    materials: HashMap<String, Material>,
    bones: Vec<(Transform, Transform, i64, usize)>,
    skeleton: HashMap<String, usize>,
    movable: bool,
    name: String,
    tags: Vec<String>,
    needs_update: bool,
    pub canvas: Option<Canvas>,
    pub buffer_bindings: BufferBindings,
}
impl Object {
    pub fn create(object_type: ObjectType, meshes: Vec<(Vec<Vertex>, String)>) -> Self {
        let mut materials = HashMap::new();
        materials.insert(
            "default".to_string(),
            Material {
                texture: "textures/missing.png".to_string(),
                displacement: "".to_string(),
                color: (1.0, 1.0, 1.0),
                image: None,
                image_data: None,
            },
        );
        Self {
            object_type,
            transform: Transform::zero(),
            vertices: meshes,
            materials,
            bones: Vec::new(),
            skeleton: HashMap::new(),
            movable: false,
            name: "unnamed".to_string(),
            tags: Vec::new(),
            needs_update: false,
            canvas: None,
            buffer_bindings: BufferBindings::empty(),
        }
    }

    pub fn set_needs_update(&mut self, needs_update: bool) {
        self.needs_update = needs_update;
    }
    pub fn needs_update(&self) -> bool {
        self.needs_update
    }

    pub fn add_tag(&mut self, tag: String) {
        self.tags.push(tag);
    }
    pub fn get_tags(&self) -> &[String] {
        &self.tags
    }
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    pub fn add_material(&mut self, material: Material, name: String) {
        self.materials.insert(name, material);
    }
    pub fn add_meshes(&mut self, meshes: Vec<(Vec<Vertex>, String)>) {
        self.vertices.extend(meshes);
    }

    pub fn set_canvas(&mut self, canvas: Canvas) {
        self.canvas = Some(canvas);
    }
    pub fn build_canvas(&mut self, world: &mut World) {
        if let Some(canvas) = self.canvas.as_mut() {
            canvas.build(world);
        }
    }

    pub fn set_position(&mut self, x: f32, y: f32, z: f32) {
        self.transform.position = Vector3::new(x, y, z);
    }
    pub fn set_scale(&mut self, x: f32, y: f32, z: f32) {
        self.transform.scale = Vector3::new(x, y, z);
    }
    pub fn set_rotation(&mut self, x: f32, y: f32, z: f32) {
        self.transform.rotation = Vector3::new(x, y, z);
    }
    pub fn set_rotation_y(&mut self, rotation: f32) {
        self.transform.rotation.y = rotation;
    }
    pub fn set_vertices(&mut self, vertices: Vec<(Vec<Vertex>, String)>) {
        self.vertices = vertices;
    }
    pub fn set_object_type(&mut self, object_type: ObjectType) {
        self.object_type = object_type;
    }

    pub fn clear_vertices(&mut self) {
        self.vertices.clear();
    }
    pub fn set_default_texture(&mut self, texture: &str) {
        self.materials.insert(
            "default".to_string(),
            Material {
                texture: texture.to_string(),
                displacement: "".to_string(),
                color: (1.0, 1.0, 1.0),
                image: None,
                image_data: None,
            },
        );
    }
    pub fn set_displacement(&mut self, texture: &str) {
        for material in self.materials.values_mut() {
            material.displacement = texture.to_string();
        }
    }

    pub fn set_bones(
        &mut self,
        bones: HashMap<i64, (usize, Transform, String, i64, usize)>,
        position: Vector3<f32>,
        rotation: Vector3<f32>,
        scale: Vector3<f32>,
    ) {
        let mut bones_converted: Vec<(Transform, Transform, i64, usize)> =
            new_bone_vec(bones.len());
        for bone in bones {
            if bone.1.0 > bones_converted.len() {
                continue;
            }
            bones_converted[bone.1.0] = (
                Transform {
                    position,
                    rotation,
                    scale,
                },
                Transform {
                    position: bone.1.1.position,
                    rotation: bone.1.1.rotation,
                    scale: bone.1.1.scale,
                },
                bone.1.3,
                bone.1.4,
            );
        }
        self.bones = bones_converted;
    }
    pub fn set_skeleton(&mut self, skeleton: HashMap<String, usize>) {
        self.skeleton = skeleton;
    }

    pub fn set_movable(&mut self, value: bool) {
        self.movable = value;
    }
    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
    }

    pub fn get_vertices(&self) -> &Vec<(Vec<Vertex>, String)> {
        &self.vertices
    }
    pub fn get_materials(&self) -> &HashMap<String, Material> {
        &self.materials
    }
    pub fn get_object_type(&self) -> ObjectType {
        self.object_type
    }

    pub fn get_bones(&self) -> &Vec<(Transform, Transform, i64, usize)> {
        &self.bones
    }
    pub fn get_skeleton(&self) -> &HashMap<String, usize> {
        &self.skeleton
    }

    pub fn get_movable(&self) -> bool {
        self.movable
    }
    pub fn get_position(&self) -> Vector3<f32> {
        self.transform.position
    }
    pub fn get_rotation(&self) -> Vector3<f32> {
        self.transform.rotation
    }
    pub fn get_scale(&self) -> Vector3<f32> {
        self.transform.scale
    }
    pub fn get_name(&self) -> &str {
        &self.name
    }
}
