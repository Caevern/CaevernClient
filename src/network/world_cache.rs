use futures_util::{StreamExt, stream};
use reqwest::Client;
use std::{collections::HashSet, fs, path::PathBuf, thread};
use url::Url;

use crate::{
    game_objects::{scene::Scene, world::RemoteAssets},
    setup::assets::Assets,
    ui::frame::Frame,
};

const MAX_CONCURRENT_DOWNLOADS: usize = 8;

pub fn clear_world_cache() {
    let cache_dir = world_cache_dir();
    if let Err(error) = fs::remove_dir_all(&cache_dir)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("Failed to clear world cache: {error}");
    }
}

pub fn cache_world(server_url: String, world_id: u32) {
    thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");
        if let Err(error) = runtime.block_on(download_and_cache_world(&server_url, world_id)) {
            eprintln!("Failed to cache world {world_id}: {error}");
        }
    });
}

pub fn is_world_cached(world_id: u32) -> bool {
    load_cached_world(world_id).is_some()
}

pub fn load_cached_world(world_id: u32) -> Option<(Scene, RemoteAssets)> {
    let cache_dir = world_cache_dir();
    let world_path = cache_dir.join(format!("world-{world_id}.json"));
    let world_data = fs::read(world_path).ok()?;
    let scene: Scene = serde_json::from_slice(&world_data).ok()?;
    let mut remote_assets = RemoteAssets::default();

    for (index, cae_path) in scene.cae_files.iter().enumerate() {
        let cached_path = cache_dir.join(format!("world-{world_id}-cae-{index}.cae"));
        let data = fs::read(cached_path).ok()?;
        remote_assets.cae_files.insert(cae_path.clone(), data);
    }

    for (index, frame_path) in scene.frames.iter().enumerate() {
        let cached_path = cache_dir.join(format!("world-{world_id}-frame-{index}.json"));
        if let Ok(data) = fs::read(cached_path) {
            remote_assets.frames.insert(frame_path.clone(), data);
        }
    }

    Some((scene, remote_assets))
}

pub fn cache_world_assets(
    world_id: u32,
    scene: &Scene,
    remote_assets: &RemoteAssets,
) -> Result<(), String> {
    let cache_dir = world_cache_dir();
    fs::create_dir_all(&cache_dir).map_err(|error| error.to_string())?;
    let world_path = cache_dir.join(format!("world-{world_id}.json"));
    let world_data = serde_json::to_vec(scene).map_err(|error| error.to_string())?;
    fs::write(world_path, world_data).map_err(|error| error.to_string())?;

    for (index, cae_path) in scene.cae_files.iter().enumerate() {
        let Some(data) = remote_assets.cae_files.get(cae_path) else {
            return Err(format!("downloaded world is missing CAE file {cae_path}"));
        };
        let cached_path = cache_dir.join(format!("world-{world_id}-cae-{index}.cae"));
        fs::write(cached_path, data).map_err(|error| error.to_string())?;
    }

    for (index, frame_path) in scene.frames.iter().enumerate() {
        let cached_path = cache_dir.join(format!("world-{world_id}-frame-{index}.json"));
        match remote_assets.frames.get(frame_path) {
            Some(data) => fs::write(cached_path, data).map_err(|error| error.to_string())?,
            None => {
                let _ = fs::remove_file(cached_path);
            }
        }
    }

    Ok(())
}

pub async fn download_assets(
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

    let frame_paths: HashSet<String> = scene.frames.iter().cloned().collect();
    for (path, result) in download_files(client, &base_url, frame_paths).await {
        match result {
            Ok(data) => match Frame::from_bytes(&data) {
                Ok(frame) => {
                    model_paths.insert(frame.model);
                    texture_paths.insert(frame.texture);
                    remote_assets.frames.insert(path, data);
                }
                Err(error) => println!("Frame {path} from the server is invalid: {error}"),
            },
            Err(error) => {
                println!("Frame {path} not on the server ({error}), trying embedded assets");
            }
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

async fn download_and_cache_world(server_url: &str, world_id: u32) -> Result<(), String> {
    let client = Client::new();
    let world_url = format!("http://{server_url}/worlds/{world_id}/world.json");
    let world_bytes = client
        .get(&world_url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .bytes()
        .await
        .map_err(|error| error.to_string())?
        .to_vec();
    let scene: Scene = serde_json::from_slice(&world_bytes).map_err(|error| error.to_string())?;
    let remote_assets = download_assets(&client, &world_url, &scene).await?;
    cache_world_assets(world_id, &scene, &remote_assets)?;
    Ok(())
}

fn world_cache_dir() -> PathBuf {
    std::env::temp_dir().join("caevern-world-cache")
}

async fn download_file(client: &Client, base_url: &Url, path: &str) -> Result<Vec<u8>, String> {
    let url = base_url
        .join(path)
        .map_err(|error| format!("invalid path {path}: {error}"))?;
    println!("Downloading: {url}");

    client
        .get(url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .bytes()
        .await
        .map_err(|error| error.to_string())
        .map(|bytes| bytes.to_vec())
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
