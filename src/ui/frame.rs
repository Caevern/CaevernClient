use cgmath::Vector3;
use serde::Deserialize;

use crate::{
    game_objects::{
        object::{Object, ObjectType},
        world::{RemoteAssets, World},
    },
    renderer::{transform::Transform, vertex::create_vertices_skinned},
    setup::{assets::Assets, fonts::load_font_uvs},
    ui::{
        canvas::Canvas,
        widget::Widget,
        widgets::{button::Button, label::Label},
    },
};

pub const DEFAULT_FRAME: &str = "frames/tablet.json";

const FONT: &str = "fonts/NotoSansJP.ttf";

#[derive(Debug, Deserialize)]
pub struct Frame {
    pub name: String,

    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_texture")]
    pub texture: String,
    #[serde(default)]
    pub model_transform: FrameTransform,
    #[serde(default = "default_position")]
    pub position: [f32; 3],

    #[serde(default)]
    pub layout: FrameLayout,
    #[serde(default)]
    pub elements: Vec<FrameElement>,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct FrameTransform {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for FrameTransform {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.05],
            rotation: [0.0, 90.0, 0.0],
            scale: [0.001, 0.005, 0.005],
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct FrameLayout {
    pub origin: [f32; 2],
    pub spacing: f32,
    pub depth: f32,
}

impl Default for FrameLayout {
    fn default() -> Self {
        Self {
            origin: [-0.5, 0.3],
            spacing: 0.3,
            depth: -0.005,
        }
    }
}

impl FrameLayout {
    fn position(&self, index: usize) -> [f32; 3] {
        [
            self.origin[0],
            self.origin[1] - self.spacing * index as f32,
            self.depth,
        ]
    }
}

#[derive(Debug, Deserialize)]
pub struct FrameElement {
    #[serde(rename = "type")]
    pub kind: ElementKind,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub position: Option<[f32; 3]>,
    #[serde(default = "default_color")]
    pub color: [f32; 3],
    #[serde(default)]
    pub action: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    Label,
    Button,
}

fn default_model() -> String {
    "models/tablet.fbx".to_string()
}

fn default_texture() -> String {
    "textures/tablet.png".to_string()
}

fn default_position() -> [f32; 3] {
    [0.0, -10.0, 0.0]
}

fn default_color() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

impl Frame {
    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(data).map_err(|error| error.to_string())
    }

    pub fn embedded(path: &str) -> Result<Self, String> {
        let file = Assets::get(path).ok_or_else(|| format!("frame {path} is not embedded"))?;
        Self::from_bytes(&file.data)
    }
}

pub fn load_frame(path: &str, remote: &RemoteAssets) -> Frame {
    let loaded = match remote.frames.get(path) {
        Some(data) => Frame::from_bytes(data),
        None => Frame::embedded(path),
    };

    loaded.unwrap_or_else(|error| {
        println!("Failed to load frame {path}: {error}, using {DEFAULT_FRAME}");
        Frame::embedded(DEFAULT_FRAME).expect("the default frame must be embedded and valid")
    })
}

fn place<W: Widget>(widget: &mut W, position: [f32; 3], color: [f32; 3]) {
    widget.set_position(position[0], position[1], position[2]);
    widget.set_text_color(color[0], color[1], color[2]);
}

pub fn create_frame(world: &mut World, frame: &Frame, remote: &RemoteAssets) {
    let mut canvas = Canvas::new();
    let font_uvs = load_font_uvs(FONT);

    for (index, element) in frame.elements.iter().enumerate() {
        let position = element
            .position
            .unwrap_or_else(|| frame.layout.position(index));

        match element.kind {
            ElementKind::Label => {
                let mut label = Label::with_text(element.text.clone(), font_uvs.clone());
                place(&mut label, position, element.color);
                label.update();
                canvas.add_child(label);
            }
            ElementKind::Button => {
                let mut button = Button::with_text(element.text.clone(), font_uvs.clone());
                button.set_action(element.action.clone());
                place(&mut button, position, element.color);
                canvas.add_child(button);
            }
        }
    }

    let model_transform = &frame.model_transform;
    let model = World::parse_model(
        &frame.model,
        Transform::new(
            Vector3::from(model_transform.position),
            Vector3::from(model_transform.rotation),
            Vector3::from(model_transform.scale),
        ),
        [1.0, 1.0, 1.0],
        remote,
    );

    let mut frame_object = Object::create(
        ObjectType::TabletMenu,
        create_vertices_skinned(&model.vertices),
    );
    frame_object.set_position(frame.position[0], frame.position[1], frame.position[2]);
    let texture = world.resolve_texture(&frame.texture, remote);
    frame_object.set_default_texture(&texture);
    frame_object.set_canvas(canvas);

    let frame_object_id = world.get_objects().len();
    frame_object.build_canvas(world);
    world.add_object_at_index(frame_object, frame_object_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: [f32; 3], expected: [f32; 3]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 1e-6, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn default_frame_matches_the_original_tablet() {
        let frame = Frame::embedded(DEFAULT_FRAME).expect("default frame should load");

        assert_eq!(frame.model, "models/tablet.fbx");
        assert_eq!(frame.texture, "textures/tablet.png");
        assert_close(frame.position, [0.0, -10.0, 0.0]);
        assert_close(frame.model_transform.position, [0.0, 0.0, 0.05]);
        assert_close(frame.model_transform.rotation, [0.0, 90.0, 0.0]);
        assert_close(frame.model_transform.scale, [0.001, 0.005, 0.005]);

        let expected = [
            (ElementKind::Label, "[CLOCK]", [-0.5, 0.3, -0.005]),
            (ElementKind::Button, "Chat", [-0.5, 0.0, -0.005]),
            (ElementKind::Button, "Core", [0.4, 0.0, -0.005]),
            (ElementKind::Label, "FPS: [FPS]", [-0.5, -0.3, -0.005]),
            (ElementKind::Label, "RAM: [RAM]", [-0.5, -0.2, -0.005]),
        ];
        assert_eq!(frame.elements.len(), expected.len());
        for (element, (kind, text, position)) in frame.elements.iter().zip(expected) {
            assert_eq!(element.kind, kind);
            assert_eq!(element.text, text);
            assert_close(
                element
                    .position
                    .unwrap_or_else(|| panic!("{text} should have a position")),
                position,
            );
            assert_close(element.color, [1.0, 1.0, 1.0]);
        }
    }

    #[test]
    fn button_action_is_deserialized() {
        let frame = Frame::from_bytes(
            br#"{
                "name": "actions",
                "elements": [{
                    "type": "button",
                    "text": "Core",
                    "action": "core"
                }]
            }"#,
        )
        .expect("button action should deserialize");

        assert_eq!(frame.elements[0].action.as_deref(), Some("core"));
    }

    #[test]
    fn creating_the_default_frame_adds_the_menu_and_its_widgets() {
        let mut world = World::default();
        let frame = Frame::embedded(DEFAULT_FRAME).expect("default frame should load");

        create_frame(&mut world, &frame, &RemoteAssets::default());

        assert_eq!(world.objects.len(), 6);
        assert!((0..6).all(|id| world.objects.contains_key(&id)));

        let menus: Vec<_> = world
            .objects
            .values()
            .filter(|object| object.get_object_type() == ObjectType::TabletMenu)
            .collect();
        assert_eq!(menus.len(), 1);

        let canvas = menus[0].canvas.as_ref().expect("menu should have a canvas");
        let placeholders: Vec<_> = canvas
            .children
            .iter()
            .map(|child| child.get_text_placeholder())
            .collect();
        assert_eq!(
            placeholders,
            ["[CLOCK]", "Chat", "Core", "FPS: [FPS]", "RAM: [RAM]"]
        );
        for child in &canvas.children {
            assert!(world.objects.contains_key(&child.get_id()));
        }
        assert!(world.textures.contains("textures/tablet.png"));
    }

    #[test]
    fn minimal_frame_uses_defaults() {
        let frame = Frame::from_bytes(br#"{"name": "bare"}"#).expect("minimal frame should load");

        assert_eq!(frame.model, "models/tablet.fbx");
        assert_eq!(frame.texture, "textures/tablet.png");
        assert_close(frame.model_transform.scale, [0.001, 0.005, 0.005]);
        assert!(frame.elements.is_empty());
    }

    #[test]
    fn elements_without_a_position_are_stacked_by_the_layout() {
        let frame = Frame::from_bytes(
            br#"{
                "name": "stacked",
                "layout": {"origin": [1.0, 2.0], "spacing": 0.5, "depth": -0.01},
                "elements": [
                    {"type": "label", "text": "a"},
                    {"type": "button", "text": "b"},
                    {"type": "label", "text": "c", "position": [9.0, 9.0, 9.0]}
                ]
            }"#,
        )
        .expect("frame should load");

        assert_close(frame.layout.position(0), [1.0, 2.0, -0.01]);
        assert_close(frame.layout.position(1), [1.0, 1.5, -0.01]);
        assert_eq!(frame.elements[2].position, Some([9.0, 9.0, 9.0]));
    }

    #[test]
    fn unknown_attributes_are_ignored_but_unknown_element_types_are_rejected() {
        assert!(Frame::from_bytes(br#"{"name": "x", "something_new": 1}"#).is_ok());
        assert!(Frame::from_bytes(br#"{"name": "x", "elements": [{"type": "slider"}]}"#).is_err());
    }

    #[test]
    fn invalid_remote_frame_falls_back_to_the_default() {
        let mut remote = RemoteAssets::default();
        remote
            .frames
            .insert("frames/broken.json".to_string(), b"not json".to_vec());

        assert_eq!(load_frame("frames/broken.json", &remote).name, "tablet");
        assert_eq!(load_frame("frames/missing.json", &remote).name, "tablet");
    }
}
