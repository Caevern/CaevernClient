use reqwest::Client;
use std::{collections::HashMap, sync::mpsc::Sender, thread};
use url::Url;

use crate::{
    game::engine_command::EngineCommand,
    game_objects::{scene::Scene, world::World},
};

pub fn get_world(engine_command_tx: Sender<EngineCommand>, server_url: String, world_id: u32) {
    thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");

        runtime.block_on(async move {
            let client = Client::new();

            let world_url = format!("http://{server_url}/worlds/{world_id}/world.json");
            match load_world_config(&client, &world_url).await {
                Ok(scene) => {
                    println!("Loading scene: {}", scene.name);

                    match download_cae_files(&client, &world_url, &scene.cae_files).await {
                        Ok(cae_files) => {
                            let mut world = World::new();
                            world.load_from_scene_with_cae(scene, &cae_files);
                            engine_command_tx
                                .send(EngineCommand::LoadWorldData(Box::new(world)))
                                .ok();
                        }
                        Err(err) => eprintln!("Failed to load CAE files: {err}"),
                    }
                }
                Err(err) => eprintln!("Failed to load world: {err}"),
            }
        });
    });
}

async fn load_world_config(client: &Client, world_url: &str) -> Result<Scene, String> {
    println!("Loading world from: {world_url}");

    let scene: Scene = client
        .get(world_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    Ok(scene)
}

async fn download_cae_files(
    client: &Client,
    world_url: &str,
    cae_paths: &[String],
) -> Result<HashMap<String, Vec<u8>>, String> {
    let world_url = Url::parse(world_url).map_err(|error| error.to_string())?;
    let mut cae_files = HashMap::new();

    for cae_path in cae_paths {
        let cae_url = world_url
            .join(cae_path)
            .map_err(|error| format!("invalid CAE path {cae_path}: {error}"))?;
        println!("Loading CAE from: {cae_url}");

        let data = client
            .get(cae_url)
            .send()
            .await
            .map_err(|error| error.to_string())?
            .error_for_status()
            .map_err(|error| error.to_string())?
            .bytes()
            .await
            .map_err(|error| error.to_string())?
            .to_vec();

        cae_files.insert(cae_path.clone(), data);
    }

    Ok(cae_files)
}
