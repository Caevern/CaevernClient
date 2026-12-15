use serde::{Deserialize, Serialize};

use crate::setup::assets::Assets;

#[derive(Debug, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub creator: String,

    pub spawn: Spawn,

    #[serde(default = "default_strings")]
    pub cae_files: Vec<String>,
    #[serde(default = "default_strings")]
    pub module_files: Vec<String>,
    #[serde(default = "default_strings")]
    pub frames: Vec<String>,

    pub objects: Vec<Object>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Spawn {
    #[serde(default = "default_position")]
    pub position: [f32; 3],
    #[serde(default = "default_rotation")]
    pub rotation: [f32; 3],
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Object {
    #[serde(default = "default_name")]
    pub name: String,
    #[serde(default = "default_strings")]
    pub tags: Vec<String>,

    #[serde(default = "default_on")]
    pub is_static: bool,
    #[serde(default = "default_off")]
    pub render_bones: bool,

    pub reference: String,

    #[serde(default = "default_texture")]
    pub texture: String,

    #[serde(default = "default_materials")]
    pub materials: Vec<Material>,
    #[serde(default = "default_color")]
    pub color: [f32; 3],

    #[serde(default = "default_skeleton")]
    pub skeleton: Vec<BoneIdentifier>,

    #[serde(default = "default_displace")]
    pub displace: String,

    pub transform: Transform,
}

fn default_name() -> String {
    "unnamed".to_string()
}

fn default_off() -> bool {
    false
}
fn default_on() -> bool {
    true
}

fn default_texture() -> String {
    "textures/missing.png".to_string()
}

fn default_strings() -> Vec<String> {
    Vec::new()
}
fn default_materials() -> Vec<Material> {
    Vec::new()
}
fn default_skeleton() -> Vec<BoneIdentifier> {
    Vec::new()
}

fn default_displace() -> String {
    "".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub texture: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BoneIdentifier {
    pub body_part: String,
    pub bone_name: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default = "default_position")]
    pub position: [f32; 3],

    #[serde(default = "default_rotation")]
    pub rotation: [f32; 3],

    #[serde(default = "default_scale")]
    pub scale: [f32; 3],
}

fn default_position() -> [f32; 3] {
    [0.0, 0.0, 0.0]
}

fn default_rotation() -> [f32; 3] {
    [0.0, 0.0, 0.0]
}

fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_color() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

pub fn load_scene(path: &str) -> Result<Scene, Box<dyn std::error::Error>> {
    let data = Assets::get(path).expect("Failed to get scene").data;
    let scene: Scene = serde_json::from_slice(&data)?;
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::Scene;

    #[test]
    fn deserializes_scene_defaults() {
        let scene: Scene = serde_json::from_str(
            r#"{
                "name": "Test scene",
                "creator": "Test author",
                "spawn": {},
                "objects": [{
                    "reference": "models/test.fbx",
                    "transform": {}
                }]
            }"#,
        )
        .expect("minimal scene should deserialize");

        assert_eq!(scene.name, "Test scene");
        assert_eq!(scene.creator, "Test author");
        assert_eq!(scene.cae_files, Vec::<String>::new());
        assert_eq!(scene.module_files, Vec::<String>::new());
        assert_eq!(scene.frames, Vec::<String>::new());
        assert_eq!(scene.spawn.position, [0.0, 0.0, 0.0]);
        assert_eq!(scene.spawn.rotation, [0.0, 0.0, 0.0]);

        let object = &scene.objects[0];
        assert_eq!(object.name, "unnamed");
        assert!(object.is_static);
        assert!(!object.render_bones);
        assert_eq!(object.texture, "textures/missing.png");
        assert_eq!(object.color, [1.0, 1.0, 1.0]);
        assert_eq!(object.transform.position, [0.0, 0.0, 0.0]);
        assert_eq!(object.transform.rotation, [0.0, 0.0, 0.0]);
        assert_eq!(object.transform.scale, [1.0, 1.0, 1.0]);
    }

    #[test]
    fn deserializes_explicit_scene_values() {
        let scene: Scene = serde_json::from_str(
            r#"{
                "name": "Configured scene",
                "creator": "Tester",
                "spawn": {
                    "position": [1.0, 2.0, 3.0],
                    "rotation": [4.0, 5.0, 6.0]
                },
                "cae_files": ["world.cae"],
                "module_files": ["module.wasm"],
                "frames": ["frames/custom.json", "frames/second.json"],
                "objects": [{
                    "name": "crate",
                    "tags": ["interactive"],
                    "is_static": false,
                    "render_bones": true,
                    "reference": "models/crate.fbx",
                    "texture": "textures/crate.png",
                    "materials": [{"name": "metal", "texture": "textures/metal.png"}],
                    "color": [0.1, 0.2, 0.3],
                    "skeleton": [{"body_part": "hand", "bone_name": "Hand.L"}],
                    "displace": "textures/crate-height.png",
                    "transform": {
                        "position": [7.0, 8.0, 9.0],
                        "rotation": [10.0, 11.0, 12.0],
                        "scale": [2.0, 3.0, 4.0]
                    }
                }]
            }"#,
        )
        .expect("configured scene should deserialize");

        assert_eq!(scene.spawn.position, [1.0, 2.0, 3.0]);
        assert_eq!(scene.spawn.rotation, [4.0, 5.0, 6.0]);
        assert_eq!(scene.cae_files, vec!["world.cae"]);
        assert_eq!(scene.module_files, vec!["module.wasm"]);
        assert_eq!(
            scene.frames,
            vec!["frames/custom.json", "frames/second.json"]
        );

        let object = &scene.objects[0];
        assert_eq!(object.name, "crate");
        assert_eq!(object.tags, vec!["interactive"]);
        assert!(!object.is_static);
        assert!(object.render_bones);
        assert_eq!(object.materials[0].texture, "textures/metal.png");
        assert_eq!(object.skeleton[0].bone_name, "Hand.L");
        assert_eq!(object.displace, "textures/crate-height.png");
        assert_eq!(object.transform.scale, [2.0, 3.0, 4.0]);
    }

    #[test]
    fn rejects_scene_without_required_fields() {
        let result = serde_json::from_str::<Scene>(r#"{"name":"incomplete"}"#);

        assert!(result.is_err());
    }
}
