use wasmtime::Caller;

use crate::{modules::host::HostState, network::world_cache::cache_world};

pub fn network_cache_world(caller: Caller<'_, HostState>, world_id: u32) {
    cache_world(caller.data().server_url.clone(), world_id);
}
