use cgmath::Vector3;
use futures_util::{FutureExt, SinkExt, StreamExt, TryStreamExt};
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    f32, println,
    sync::mpsc::{Receiver, Sender},
};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tungstenite::Message;

use crate::{
    network::{avatar_updates::AvatarUpdate, user_updates::UserUpdate},
    renderer::transform::Transform,
};

pub async fn start_user_handler(
    mut socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    data_thread_rx: Receiver<UserUpdate>,
    avatar_thread_tx: Sender<AvatarUpdate>,
    user_id: u32,
) {
    tokio::spawn(async move {
        let mut users_loaded = HashMap::new();
        let mut pending_job = None;
        let mut world_ready = true;

        loop {
            let job = pending_job.take().or_else(|| data_thread_rx.recv().ok());
            if let Some(mut job) = job {
                if matches!(job, UserUpdate::SendUserPosition(_)) {
                    while let Ok(newer_job) = data_thread_rx.try_recv() {
                        if matches!(newer_job, UserUpdate::SendUserPosition(_)) {
                            job = newer_job;
                        } else {
                            pending_job = Some(newer_job);
                            break;
                        }
                    }
                }

                match job {
                    UserUpdate::SendUserPosition(transform) => {
                        let mut data_sending = vec![8];
                        for byte in transform.position.x.to_be_bytes() {
                            data_sending.push(byte);
                        }
                        for byte in transform.position.y.to_be_bytes() {
                            data_sending.push(byte);
                        }
                        for byte in transform.position.z.to_be_bytes() {
                            data_sending.push(byte);
                        }
                        for byte in transform.rotation.x.to_be_bytes() {
                            data_sending.push(byte);
                        }
                        for byte in transform.rotation.y.to_be_bytes() {
                            data_sending.push(byte);
                        }
                        for byte in transform.rotation.z.to_be_bytes() {
                            data_sending.push(byte);
                        }

                        let _ = socket.send(Message::Binary(data_sending.into())).await;
                    }

                    UserUpdate::UpdateAvatarId(temp_user_id, object_id) => {
                        users_loaded.insert(temp_user_id, object_id);
                    }

                    UserUpdate::SwitchWorld(world_id) => {
                        users_loaded.clear();
                        world_ready = false;
                        let mut data_sending = vec![7];
                        data_sending.extend_from_slice(&world_id.to_be_bytes());
                        let _ = socket.send(Message::Binary(data_sending.into())).await;
                    }

                    UserUpdate::SendReadySignal => {
                        println!("SENT READY SIGNAL");
                        users_loaded.clear();
                        world_ready = true;
                        let _ = socket.send(Message::Binary(vec![2].into())).await;
                    }
                }
            }

            if let Some(Ok(mut result)) = socket.next().await {
                while let Some(Ok(Some(newest))) = socket.try_next().now_or_never() {
                    result = newest;
                }

                let data = result.into_data();
                if !data.is_empty() {
                    match data[0] {
                        3 if !world_ready => {}
                        3 => {
                            let player_amount = (data.len() - 1) / 28;
                            let mut active_users = HashSet::with_capacity(player_amount);

                            for i in 0..player_amount {
                                let player_id = u32::from_be_bytes([
                                    data[(i * 28) + 1],
                                    data[(i * 28) + 2],
                                    data[(i * 28) + 3],
                                    data[(i * 28) + 4],
                                ]);

                                active_users.insert(player_id);

                                let transform = Transform::new(
                                    Vector3::new(
                                        f32::from_be_bytes([
                                            data[(i * 28) + 5],
                                            data[(i * 28) + 6],
                                            data[(i * 28) + 7],
                                            data[(i * 28) + 8],
                                        ]),
                                        f32::from_be_bytes([
                                            data[(i * 28) + 9],
                                            data[(i * 28) + 10],
                                            data[(i * 28) + 11],
                                            data[(i * 28) + 12],
                                        ]),
                                        f32::from_be_bytes([
                                            data[(i * 28) + 13],
                                            data[(i * 28) + 14],
                                            data[(i * 28) + 15],
                                            data[(i * 28) + 16],
                                        ]),
                                    ),
                                    Vector3::new(
                                        f32::from_be_bytes([
                                            data[(i * 28) + 17],
                                            data[(i * 28) + 18],
                                            data[(i * 28) + 19],
                                            data[(i * 28) + 20],
                                        ]),
                                        f32::from_be_bytes([
                                            data[(i * 28) + 21],
                                            data[(i * 28) + 22],
                                            data[(i * 28) + 23],
                                            data[(i * 28) + 24],
                                        ]) - f32::consts::PI,
                                        f32::from_be_bytes([
                                            data[(i * 28) + 25],
                                            data[(i * 28) + 26],
                                            data[(i * 28) + 27],
                                            data[(i * 28) + 28],
                                        ]),
                                    ),
                                    Vector3::new(1.0, 1.0, 1.0),
                                );

                                match users_loaded.entry(player_id) {
                                    Entry::Vacant(entry) => {
                                        entry.insert(0);

                                        println!("Registering user with id: {}", player_id);

                                        avatar_thread_tx
                                            .send(AvatarUpdate::RegisterUser(transform, player_id))
                                            .expect("Registering user failed");
                                    }

                                    Entry::Occupied(entry) => {
                                        let object_id = *entry.get();
                                        if object_id == 0 {
                                            continue;
                                        }

                                        avatar_thread_tx
                                            .send(AvatarUpdate::SetUserPosition(
                                                transform, object_id,
                                            ))
                                            .expect("Setting avatar position failed");
                                    }
                                }
                            }

                            let removed_users: Vec<(u32, usize)> = users_loaded
                                .iter()
                                .filter_map(|(player_id, object_id)| {
                                    (!active_users.contains(player_id))
                                        .then_some((*player_id, *object_id))
                                })
                                .collect();
                            for (player_id, object_id) in removed_users {
                                users_loaded.remove(&player_id);
                                if object_id != 0 {
                                    avatar_thread_tx
                                        .send(AvatarUpdate::RemoveUser(object_id))
                                        .expect("Removing user failed");
                                }
                            }
                        }
                        0 => {}
                        _ => {
                            println!("Unknown Command ({})", data[0]);
                        }
                    }
                }
            } else {
                println!("Socket has closed, removed client: {}", user_id);
            }
        }
    });
}
