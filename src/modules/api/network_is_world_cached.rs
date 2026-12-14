use wasmtime::Caller;

use crate::{modules::host::HostState, network::world_cache::is_world_cached};

pub fn network_is_world_cached(_caller: Caller<'_, HostState>, world_id: u32) -> u32 {
    is_world_cached(world_id) as u32
}
