use wasmtime::{Caller, Extern, anyhow};

use crate::modules::host::HostState;

pub fn game_get_tags(
    mut caller: Caller<'_, HostState>,
    object_id: u32,
    buffer_ptr: u32,
    buffer_len: u32,
) -> u32 {
    let tags = {
        let data = caller.data();
        let world = data.world.borrow();

        world.get_object(object_id as usize).get_tags().to_vec()
    };

    let mut encoded = Vec::new();
    encoded.extend_from_slice(&(tags.len() as u32).to_le_bytes());

    for tag in &tags {
        let bytes = tag.as_bytes();

        encoded.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        encoded.extend_from_slice(bytes);
    }

    let required = encoded.len() as u32;

    if buffer_len == 0 {
        return required;
    }
    if buffer_len < required {
        return required;
    }

    let memory = caller
        .get_export("memory")
        .and_then(Extern::into_memory)
        .ok_or_else(|| anyhow::anyhow!("guest memory export not found"))
        .expect("WASM memory export not found");

    memory
        .write(&mut caller, buffer_ptr as usize, &encoded)
        .expect("Failed to write to memory");

    required
}
