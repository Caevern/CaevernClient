use futures_util::{StreamExt, stream};
use reqwest::Client;
use std::{collections::HashSet, sync::mpsc::Sender, thread};
use url::Url;

use crate::{
    game::engine_command::EngineCommand,
    game_objects::{
        scene::Scene,
        world::{RemoteAssets, World},
    },
    setup::assets::Assets,
};

const MAX_CONCURRENT_DOWNLOADS: usize = 8;

pub fn get_world(engine_command_tx: Sender<EngineCommand>, server_url: String, world_id: u32) {
    thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");

        runtime.block_on(async move {
            let client = Client::new();

            let world_url = format!("http://{server_url}/worlds/{world_id}/world.json");
            match load_world_config(&client, &world_url).await {
                Ok(scene) => {
                    println!("Loading scene: {}", scene.name);

                    match download_assets(&client, &world_url, &scene).await {
                        Ok(remote_assets) => {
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

async fn download_file(client: &Client, base_url: &Url, path: &str) -> Result<Vec<u8>, String> {
    let url = base_url
        .join(path)
        .map_err(|error| format!("invalid path {path}: {error}"))?;
    println!("Downloading: {url}");

    let data = client
        .get(url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .bytes()
        .await
        .map_err(|error| error.to_string())?
        .to_vec();

    Ok(data)
}

async fn download_assets(
    client: &Client,
    world_url: &str,
    scene: &Scene,
) -> Result<RemoteAssets, String> {
    let base_url = Url::parse(world_url).map_err(|error| error.to_string())?;
    let mut remote_assets = RemoteAssets::default();

    for cae_path in &scene.cae_files {
        let data = download_file(client, &base_url, cae_path)
            .await
            .map_err(|error| format!("CAE file {cae_path}: {error}"))?;
        remote_assets.cae_files.insert(cae_path.clone(), data);
    }

    let mut model_paths = HashSet::new();
    let mut texture_paths = HashSet::new();
    for object in &scene.objects {
        model_paths.insert(object.reference.clone());
        texture_paths.insert(object.texture.clone());
        if !object.displace.is_empty() {
            texture_paths.insert(object.displace.clone());
        }
        for material in &object.materials {
            texture_paths.insert(material.texture.clone());
        }
    }

    for (path, result) in download_files(client, &base_url, model_paths).await {
        match result {
            Ok(data) => {
                remote_assets.models.insert(path, data);
            }
            Err(error) if Assets::get(&path).is_some() => {
                println!("Model {path} not on the server ({error}), using the embedded one");
            }
            Err(error) => {
                return Err(format!(
                    "model {path} is neither on the server nor embedded: {error}"
                ));
            }
        }
    }

    for (path, result) in download_files(client, &base_url, texture_paths).await {
        match result {
            Ok(data) => match image::load_from_memory(&data) {
                Ok(image) => {
                    remote_assets.textures.insert(path, image);
                }
                Err(error) => println!("Texture {path} from the server is invalid: {error}"),
            },
            Err(error) => {
                println!("Texture {path} not on the server ({error}), trying embedded assets");
            }
        }
    }

    Ok(remote_assets)
}

async fn download_files(
    client: &Client,
    base_url: &Url,
    paths: HashSet<String>,
) -> Vec<(String, Result<Vec<u8>, String>)> {
    stream::iter(paths)
        .map(|path| async move {
            let result = download_file(client, base_url, &path).await;
            (path, result)
        })
        .buffer_unordered(MAX_CONCURRENT_DOWNLOADS)
        .collect()
        .await
}
