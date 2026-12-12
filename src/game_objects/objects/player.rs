use cgmath::{InnerSpace, Quaternion, Rad, Rotation3, Vector3};
use std::f32::consts::FRAC_PI_2;

use crate::renderer::{transform::Pose, transforms::quaternion_to_euler};

const MAX_PITCH: f32 = FRAC_PI_2 / 1.01;

pub type Angles = (f32, f32, f32);

pub struct Player {
    pub transform: Pose,
    pub camera: Pose,
    pub camera_offset: Pose,
    pub forces: Vector3<f32>,

    pub height: f32,

    pub is_grounded: bool,
    pub walking_speed: f32,
    pub jump_force: f32,
    pub gravity: f32,

    pub sensitivity: f32,
    pub muted: bool,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            transform: Pose::zero(),
            camera: Pose::zero(),
            camera_offset: Pose::zero(),
            forces: Vector3::new(0.0, 0.0, 0.0),

            height: 1.6,

            is_grounded: true,
            walking_speed: 3.5,
            jump_force: 4.0,
            gravity: 30.0,

            sensitivity: 0.35,
            muted: false,
        }
    }
}
impl Player {
    pub fn add_force(&mut self, x: f32, y: f32, z: f32) {
        self.forces.x += x;
        self.forces.y += y;
        self.forces.z += z;
    }

    pub fn rotate_look(&mut self, yaw: f32, pitch: f32) {
        let current_pitch = self.camera_pitch();
        let target_pitch = (current_pitch + pitch).clamp(-MAX_PITCH, MAX_PITCH);

        let yaw_rotation = Quaternion::from_axis_angle(Vector3::unit_y(), Rad(-yaw));
        let pitch_rotation =
            Quaternion::from_axis_angle(Vector3::unit_z(), Rad(target_pitch - current_pitch));

        self.camera.rotation = (yaw_rotation * self.camera.rotation * pitch_rotation).normalize();
    }

    pub fn camera_forward(&self) -> Vector3<f32> {
        self.camera.rotation * Vector3::unit_x()
    }

    pub fn camera_pitch(&self) -> f32 {
        self.camera_forward().y.clamp(-1.0, 1.0).asin()
    }

    pub fn camera_yaw(&self) -> f32 {
        let forward = self.camera_forward();
        forward.z.atan2(forward.x)
    }

    pub fn camera_angles(&self) -> Angles {
        (self.camera_pitch(), self.camera_yaw(), 0.0)
    }

    pub fn offset_angles(&self) -> Angles {
        quaternion_to_euler(self.camera_offset.rotation)
    }

    pub fn view_angles(&self) -> Angles {
        let camera = self.camera_angles();
        let offset = self.offset_angles();
        (
            camera.0 + offset.0,
            camera.1 + offset.1,
            camera.2 + offset.2,
        )
    }

    pub fn forward(&self) -> Vector3<f32> {
        let (pitch, yaw, _) = self.view_angles();
        Vector3::new(
            yaw.cos() * pitch.cos(),
            pitch.sin(),
            yaw.sin() * pitch.cos(),
        )
        .normalize()
    }

    pub fn facing_object_rotation(&self) -> [f32; 3] {
        let (pitch, yaw, roll) = self.view_angles();
        [-pitch, -yaw + FRAC_PI_2, -roll]
    }
}
