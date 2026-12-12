use cgmath::*;

use crate::{game_objects::objects::player::Player, interract::input_state::InputState};

pub fn rotate_camera(player: &mut Player, mouse: &Vector2<f32>, frame_time: f32) {
    let scale = frame_time * player.sensitivity;
    player.rotate_look(-mouse.x * scale, mouse.y * scale);
}

pub fn get_camera_movement(
    player: &mut Player,
    input: &InputState,
    forward: Vector3<f32>,
    frame_time: f32,
) -> Vector3<f32> {
    let mut forward_x = forward[0];
    let mut forward_z = forward[2];

    let len = (forward_x * forward_x + forward_z * forward_z).sqrt();
    if len > 0.0 {
        forward_x /= len;
        forward_z /= len;
    }

    let yaw = player.view_angles().1;
    let right = Vector3::new(yaw.sin(), 0.0, -yaw.cos()).normalize();

    let mut walking_force = Vector3::new(0.0, 0.0, 0.0);

    if input.forewards {
        walking_force.x += frame_time * forward_x * player.walking_speed;
        walking_force.z += frame_time * forward_z * player.walking_speed;
    }
    if input.backwards {
        walking_force.x -= frame_time * forward_x * player.walking_speed;
        walking_force.z -= frame_time * forward_z * player.walking_speed;
    }
    if input.left {
        walking_force.x += frame_time * right[0] * player.walking_speed;
        walking_force.z += frame_time * right[2] * player.walking_speed;
    }
    if input.right {
        walking_force.x -= frame_time * right[0] * player.walking_speed;
        walking_force.z -= frame_time * right[2] * player.walking_speed;
    }
    if input.jump && player.is_grounded {
        player.add_force(0.0, player.jump_force, 0.0);
        player.is_grounded = false;
    }
    walking_force
}
