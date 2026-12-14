use wasmtime::Caller;

use crate::{game_objects::world::TextureAssignment, modules::host::HostState};

pub fn game_set_image(
    mut caller: Caller<'_, HostState>,
    object_id: u32,
    texture_ptr: u32,
    texture_len: u32,
) {
    let Some(memory) = caller
        .get_export("memory")
        .and_then(|export| export.into_memory())
    else {
        return;
    };
    let data = memory.data(&caller);
    let start = texture_ptr as usize;
    let end = start.saturating_add(texture_len as usize);
    let Ok(texture_key) = std::str::from_utf8(data.get(start..end).unwrap_or_default()) else {
        return;
    };

    caller
        .data()
        .world
        .borrow_mut()
        .assign_texture(TextureAssignment {
            object_id: object_id as usize,
            texture_key: texture_key.to_string(),
        });
}
