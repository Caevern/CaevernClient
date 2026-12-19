use std::println;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;

use tokio::runtime::Runtime;
use tokio_tungstenite::connect_async;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalPosition;
use winit::event::DeviceEvent;
use winit::event::DeviceId;
use winit::event::ElementState;
use winit::event::MouseButton;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::icon::Icon;
use winit::keyboard::KeyCode;
use winit::keyboard::PhysicalKey;
use winit::window::Window;
use winit::window::WindowAttributes;

use crate::game::update_game::Engine;
use crate::game_objects::world::World;
use crate::interract::input_state::InputState;
use crate::network::avatar_updates::AvatarUpdate;
use crate::network::is_reachable::is_server_reachable;
use crate::network::user_authenticate::authenticate_user;
use crate::network::user_handler::start_user_handler;
use crate::network::user_updates::UserUpdate;
use crate::network::voice::start_voice_handler;
use crate::renderer::render_openxr::RendererOpenXR;
use crate::renderer::render_windowed::RendererWindowed;
use crate::xr::xr_input::XrInput;
use crate::xr::xr_manager::XRManager;

pub struct GameWindow<'window> {
    pub window: Option<Arc<dyn Window>>,

    pub windowed_renderer: Option<RendererWindowed<'window>>,

    pub engine: Option<Engine>,

    pub depth_texture: Option<wgpu::Texture>,

    pub window_size: (u32, u32),

    pub render_start_time: std::time::Instant,

    pub title: String,
    pub icon: Option<Icon>,

    pub input: InputState,

    pub muted: Arc<AtomicBool>,
    pub mouse_locked: bool,
    pub use_confined: bool,

    pub xr_enabled: bool,
    pub server_url: String,

    pub menu_tablet_state: usize,
    pub core_world: Option<World>,
}

impl<'window> ApplicationHandler for GameWindow<'window> {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let (data_thread_tx, data_thread_rx) = mpsc::channel::<UserUpdate>();
        let (avatar_thread_tx, avatar_thread_rx) = mpsc::channel::<AvatarUpdate>();

        let server_url = self.server_url.clone();
        let check_runtime = Runtime::new().expect("Failed to create Tokio runtime");

        if !check_runtime.block_on(is_server_reachable(&server_url)) {
            println!("Server is unreachable: {}", server_url);
            event_loop.exit();
            return;
        }

        drop(check_runtime);

        let muted = Arc::clone(&self.muted);
        thread::spawn(move || {
            println!("Starting webserver connection");

            let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");
            runtime.block_on(async {
                if let Ok((socket, _)) = connect_async(format!("ws://{}/ws/user", server_url)).await
                {
                    let (socket, user_id) = authenticate_user(socket).await;
                    println!("User ID: {}", user_id);

                    start_user_handler(socket, data_thread_rx, avatar_thread_tx, user_id).await;
                    start_voice_handler(user_id, muted, &server_url).await;
                } else {
                    println!(
                        "Failed to connect to websocket /ws/user, not connected to any server"
                    );
                }
            });
        });

        if self.xr_enabled
            && let Ok(xr) = XRManager::new()
        {
            println!("STARTED XRManager!!!");

            let mut renderer_openxr = pollster::block_on(RendererOpenXR::new(xr));
            let xr_input =
                XrInput::new(&renderer_openxr.init.instance).expect("Failed to create xr input");
            xr_input
                .attach_to_session(&renderer_openxr.init.session)
                .expect("Failed to attach xr input to session");

            let mut engine = Engine::new(
                data_thread_tx.clone(),
                avatar_thread_rx,
                self.server_url.clone(),
            );
            engine.set_world(
                self.core_world.take().unwrap(),
                &mut renderer_openxr.buffer_collection,
                &renderer_openxr.init.device,
                &renderer_openxr.init.queue,
            );
            data_thread_tx
                .send(UserUpdate::SendReadySignal)
                .expect("Sending user ready signal failed :C");

            renderer_openxr.run_frame_loop(engine, xr_input);
        } else {
            self.engine = Some(Engine::new(
                data_thread_tx.clone(),
                avatar_thread_rx,
                self.server_url.clone(),
            ));

            let attributes = WindowAttributes::default()
                .with_title(self.title.clone())
                .with_window_icon(self.icon.clone());

            let window = event_loop.create_window(attributes).unwrap();
            let window = Arc::from(window);

            let mut renderer = pollster::block_on(RendererWindowed::new(&window));

            self.depth_texture = Some(renderer.init.device.create_texture(
                &wgpu::TextureDescriptor {
                    size: wgpu::Extent3d {
                        width: renderer.init.config.width,
                        height: renderer.init.config.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Depth24Plus,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    label: None,
                    view_formats: &[],
                },
            ));

            //renderer.set_world(self.core_world.clone());
            self.engine.as_mut().unwrap().set_world(
                self.core_world.take().unwrap(),
                &mut renderer.buffer_collection,
                &renderer.init.device,
                &renderer.init.queue,
            );

            self.window_size = (renderer.init.size.width, renderer.init.size.height);

            self.windowed_renderer = Some(renderer);
            self.window = Some(window);
        }

        data_thread_tx
            .send(UserUpdate::SendReadySignal)
            .expect("Sending user ready signal failed :C");

        self.render_start_time = std::time::Instant::now();
    }

    fn window_event(
        &mut self,
        event_loop: &dyn winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                println!("Closing Caevern");
                self.windowed_renderer = None;
                self.window = None;
                event_loop.exit()
            }

            WindowEvent::SurfaceResized(size) => {
                let renderer = self.windowed_renderer.as_mut().unwrap();
                renderer.resize(size);
                self.depth_texture = Some(renderer.init.device.create_texture(
                    &wgpu::TextureDescriptor {
                        size: wgpu::Extent3d {
                            width: renderer.init.config.width,
                            height: renderer.init.config.height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Depth24Plus,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        label: None,
                        view_formats: &[],
                    },
                ));
                self.window_size = (renderer.init.size.width, renderer.init.size.height);
            }

            WindowEvent::PointerMoved { position, .. } => {
                if !self.mouse_locked {
                    self.input.cursor_position.x = position.x as f32;
                    self.input.cursor_position.y = position.y as f32;
                }
            }

            WindowEvent::PointerButton {
                device_id: _,
                state,
                button,
                position,
                primary: _,
                is_macos_activation_click: _,
            } => {
                let is_left_button = button.mouse_button() == Some(MouseButton::Left);
                if state.is_pressed() && is_left_button {
                    self.input.cursor_position.x = position.x as f32;
                    self.input.cursor_position.y = position.y as f32;
                    self.input.left_click = true;
                }
                if state.is_pressed()
                    && is_left_button
                    && !self.mouse_locked
                    && self.menu_tablet_state == 0
                {
                    if let Err(err) = self
                        .window
                        .as_mut()
                        .unwrap()
                        .set_cursor_grab(winit::window::CursorGrabMode::Locked)
                    {
                        eprintln!("Failed to lock the cursor: {:?}", err);
                        self.use_confined = true;

                        if let Err(err) = self
                            .window
                            .as_ref()
                            .unwrap()
                            .set_cursor_grab(winit::window::CursorGrabMode::Confined)
                        {
                            eprintln!("Failed to confine the cursor: {:?}", err);
                        }
                        let window_size = self.window.as_ref().unwrap().surface_size();
                        let center_x = window_size.width as f64 / 2.0;
                        let center_y = window_size.height as f64 / 2.0;
                        self.window
                            .as_ref()
                            .unwrap()
                            .set_cursor_position(
                                winit::dpi::PhysicalPosition::new(center_x, center_y).into(),
                            )
                            .expect("Failed to set cursor position");
                    }
                    self.window.as_mut().unwrap().set_cursor_visible(false);
                    self.mouse_locked = true;
                }
            }

            WindowEvent::KeyboardInput {
                device_id: _,
                event,
                is_synthetic: _,
            } => match event.state {
                ElementState::Pressed => match event.physical_key {
                    PhysicalKey::Code(KeyCode::KeyW) => {
                        self.input.forewards = true;
                    }
                    PhysicalKey::Code(KeyCode::KeyA) => {
                        self.input.left = true;
                    }
                    PhysicalKey::Code(KeyCode::KeyS) => {
                        self.input.backwards = true;
                    }
                    PhysicalKey::Code(KeyCode::KeyD) => {
                        self.input.right = true;
                    }
                    PhysicalKey::Code(KeyCode::KeyV) => {
                        self.muted.store(false, Ordering::Relaxed);
                    }
                    PhysicalKey::Code(KeyCode::Space) => {
                        self.input.jump = true;
                    }
                    PhysicalKey::Code(KeyCode::MetaLeft)
                    | PhysicalKey::Code(KeyCode::MetaRight) => {
                        self.mouse_locked = false;
                        self.input.mouse.x = 0.0;
                        self.input.mouse.y = 0.0;
                        if let Err(err) = self
                            .window
                            .as_ref()
                            .unwrap()
                            .set_cursor_grab(winit::window::CursorGrabMode::None)
                        {
                            eprintln!("Failed to unlock the cursor: {:?}", err);
                        }
                        self.window.as_ref().unwrap().set_cursor_visible(true);
                    }
                    PhysicalKey::Code(KeyCode::Escape) => {
                        if self.menu_tablet_state == 0 {
                            self.menu_tablet_state = 2;
                            self.mouse_locked = false;
                            if let Err(err) = self
                                .window
                                .as_ref()
                                .unwrap()
                                .set_cursor_grab(winit::window::CursorGrabMode::None)
                            {
                                eprintln!("Failed to unlock the cursor: {:?}", err);
                            }
                            self.window.as_ref().unwrap().set_cursor_visible(true);
                        } else if self.menu_tablet_state == 1 {
                            self.menu_tablet_state = 3;
                            self.mouse_locked = true;
                            if !self.use_confined {
                                if let Err(err) = self
                                    .window
                                    .as_ref()
                                    .unwrap()
                                    .set_cursor_grab(winit::window::CursorGrabMode::Locked)
                                {
                                    eprintln!(
                                        "Failed to lock the cursor, switching to confined: {:?}",
                                        err
                                    );
                                    self.use_confined = true;

                                    if let Err(err) =
                                        self.window.as_ref().unwrap().set_cursor_grab(
                                            winit::window::CursorGrabMode::Confined,
                                        )
                                    {
                                        eprintln!("Failed to confine the cursor: {:?}", err);
                                    }
                                    let window_size = self.window.as_ref().unwrap().surface_size();
                                    let center_x = window_size.width as f64 / 2.0;
                                    let center_y = window_size.height as f64 / 2.0;
                                    self.window
                                        .as_ref()
                                        .unwrap()
                                        .set_cursor_position(
                                            winit::dpi::PhysicalPosition::new(center_x, center_y)
                                                .into(),
                                        )
                                        .expect("Failed to set cursor position");
                                }
                            } else {
                                if let Err(err) = self
                                    .window
                                    .as_ref()
                                    .unwrap()
                                    .set_cursor_grab(winit::window::CursorGrabMode::Confined)
                                {
                                    eprintln!("Failed to confine the cursor: {:?}", err);
                                }
                                let window_size = self.window.as_ref().unwrap().surface_size();
                                let center_x = window_size.width as f64 / 2.0;
                                let center_y = window_size.height as f64 / 2.0;
                                self.window
                                    .as_ref()
                                    .unwrap()
                                    .set_cursor_position(
                                        winit::dpi::PhysicalPosition::new(center_x, center_y)
                                            .into(),
                                    )
                                    .expect("Failed to set cursor position");
                            }
                            self.window.as_ref().unwrap().set_cursor_visible(false);
                        }
                    }
                    _ => {}
                },
                ElementState::Released => match event.physical_key {
                    PhysicalKey::Code(KeyCode::KeyW) => {
                        self.input.forewards = false;
                    }
                    PhysicalKey::Code(KeyCode::KeyA) => {
                        self.input.left = false;
                    }
                    PhysicalKey::Code(KeyCode::KeyS) => {
                        self.input.backwards = false;
                    }
                    PhysicalKey::Code(KeyCode::KeyD) => {
                        self.input.right = false;
                    }
                    PhysicalKey::Code(KeyCode::KeyV) => {
                        self.muted.store(true, Ordering::Relaxed);
                    }
                    PhysicalKey::Code(KeyCode::Space) => {
                        self.input.jump = false;
                    }
                    _ => {}
                },
            },

            WindowEvent::RedrawRequested => {
                let now = std::time::Instant::now();
                let dt = now - self.render_start_time;
                self.render_start_time = now;

                let frame_time = dt.as_secs_f32();

                let engine = self.engine.as_mut().unwrap();
                let renderer = self.windowed_renderer.as_mut().unwrap();

                engine.update(
                    &self.input,
                    frame_time,
                    &mut renderer.buffer_collection,
                    &renderer.init.device,
                    &renderer.init.queue,
                );
                renderer.update(frame_time, self.menu_tablet_state, engine, &self.input);

                if self.menu_tablet_state == 2 {
                    self.menu_tablet_state = 1;
                } else if self.menu_tablet_state == 3 {
                    self.menu_tablet_state = 0;
                }

                self.input.mouse.x = 0.0;
                self.input.mouse.y = 0.0;
                self.input.left_click = false;

                match renderer.render(self.depth_texture.as_mut().unwrap(), engine) {
                    Ok(_) => {
                        self.window.as_ref().unwrap().request_redraw();
                    }
                    Err(e) => eprintln!("{:?}", e),
                }
            }

            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &dyn ActiveEventLoop,
        _device_id: Option<DeviceId>,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::PointerMotion { delta } = event
            && self.mouse_locked
        {
            self.input.mouse.x -= delta.0 as f32 * 0.3;
            self.input.mouse.y -= delta.1 as f32 * 0.3;
            if !self.use_confined
                && let Err(err) = self.window.as_ref().unwrap().set_cursor_position(
                    LogicalPosition {
                        x: self.window_size.0 / 2,
                        y: self.window_size.1 / 2,
                    }
                    .into(),
                )
            {
                eprint!("Failed to move back cursor {:?}", err);
            }
        }
    }
}
