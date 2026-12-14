use cgmath::Vector3;
use wasmtime::Caller;

use crate::{game_objects::world::SceneCaptureRequest, modules::host::HostState};

#[allow(clippy::too_many_arguments)]
pub fn game_capture_scene(
    mut caller: Caller<'_, HostState>,
    key_ptr: u32,
    key_len: u32,
    px: f32,
    py: f32,
    pz: f32,
    rx: f32,
    ry: f32,
    rz: f32,
) {
    let Some(memory) = caller
        .get_export("memory")
        .and_then(|export| export.into_memory())
    else {
        return;
    };
    let data = memory.data(&caller);
    let start = key_ptr as usize;
    let end = start.saturating_add(key_len as usize);
    let Ok(key) = std::str::from_utf8(data.get(start..end).unwrap_or_default()) else {
        return;
    };

    caller
        .data()
        .world
        .borrow_mut()
        .request_scene_capture(SceneCaptureRequest {
            key: key.to_string(),
            position: Vector3::new(px, py, pz),
            rotation: Vector3::new(rx, ry, rz),
        });
}
