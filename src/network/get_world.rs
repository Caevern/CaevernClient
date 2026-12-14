use reqwest::Client;
use std::{sync::mpsc::Sender, thread};

use crate::{
    game::engine_command::EngineCommand,
    game_objects::{scene::Scene, world::World},
    network::world_cache::{cache_world_assets, download_assets, load_cached_world},
};

pub fn get_world(engine_command_tx: Sender<EngineCommand>, server_url: String, world_id: u32) {
    thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");

        runtime.block_on(async move {
            let client = Client::new();

            if let Some((scene, remote_assets)) = load_cached_world(world_id) {
                println!("Loading world {world_id} from cache");
                let mut world = World::new();
                world.load_from_scene_with_assets(scene, &remote_assets);
                engine_command_tx
                    .send(EngineCommand::LoadWorldData(Box::new(world)))
                    .ok();
                return;
            }

            let world_url = format!("http://{server_url}/worlds/{world_id}/world.json");
            match load_world_config(&client, &world_url).await {
                Ok(scene) => {
                    println!("Loading scene: {}", scene.name);

                    match download_assets(&client, &world_url, &scene).await {
                        Ok(remote_assets) => {
                            let _ = cache_world_assets(world_id, &scene, &remote_assets);
                            let mut world = World::new();
                            world.load_from_scene_with_assets(scene, &remote_assets);
                            engine_command_tx
                                .send(EngineCommand::LoadWorldData(Box::new(world)))
                                .ok();
                        }
                        Err(err) => eprintln!("Failed to load world assets: {err}"),
                    }
                }
                Err(err) => eprintln!("Failed to load world: {err}"),
            }
        });
    });
}

async fn load_world_config(client: &Client, world_url: &str) -> Result<Scene, String> {
    println!("Loading world from: {world_url}");

    client
        .get(world_url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .json()
        .await
        .map_err(|error| error.to_string())
}
