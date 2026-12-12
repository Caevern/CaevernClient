use crate::renderer::transform::Transform;

pub enum UserUpdate {
    SendUserPosition(Transform),
    SendReadySignal,
    SwitchWorld(u32),
    UpdateAvatarId(u32, usize), // in the network thread, loop back the avatar id in world
}
