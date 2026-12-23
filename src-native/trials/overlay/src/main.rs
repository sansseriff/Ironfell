//! TD-10.4. A single Tao window with a real wgpu swap chain and Wry webview.
//! The webview owns input. Turning the native clear colour magenta proves
//! that input reached the native host, independent of DOM paint.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wgpu::*;

#[cfg(target_os = "linux")]
fn linux_surface(instance: &Instance, window: Arc<tao::window::Window>) -> Surface<'static> {
    use std::{ffi::c_void, ptr::NonNull};
    use wgpu::rwh::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    unsafe extern "C" {
        fn underlay(display: *mut c_void, parent: *mut c_void, scale: i32) -> *mut c_void;
    }
    let display = window.display_handle().unwrap().as_raw();
    let raw = window.window_handle().unwrap().as_raw();
    let (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(mut w)) = (display, raw) else {
        return instance.create_surface(window).unwrap();
    };
    // GTK keeps the display and parent alive inside the event loop until exit.
    // The child is never handed to GTK or used for any other swap chain.
    unsafe {
        let child = underlay(
            d.display.as_ptr(),
            w.surface.as_ptr(),
            window.scale_factor() as i32,
        );
        w.surface = NonNull::new(child).expect("Wayland subsurface support");
        instance
            .create_surface_unsafe(SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(display),
                raw_window_handle: RawWindowHandle::Wayland(w),
            })
            .unwrap()
    }
}

fn main() {
    let events = EventLoop::new();
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("TD10 overlay trial")
            .with_transparent(
                cfg!(target_os = "linux")
                    && std::env::var("GDK_BACKEND").as_deref() == Ok("wayland"),
            )
            .with_decorations(false)
            .with_focused(false)
            .with_inner_size(LogicalSize::new(480, 320))
            .build(&events)
            .unwrap(),
    );
    let instance = Instance::default();
    #[cfg(windows)]
    let surface = instance.create_surface(window.clone()).unwrap();
    #[cfg(target_os = "linux")]
    let surface = linux_surface(&instance, window.clone());
    let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
        compatible_surface: Some(&surface),
        power_preference: PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .unwrap();
    let info = adapter.get_info();
    println!(
        "adapter {:?} {} {:?}",
        info.backend, info.name, info.device_type
    );
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut config = surface.get_default_config(&adapter, 1, 1).unwrap();
    let pressed = Arc::new(AtomicBool::new(false));
    let ready = Arc::new(AtomicBool::new(false));
    let builder = wry::WebViewBuilder::new()
        .with_transparent(true)
        .with_focused(false)
        .with_html(include_str!("overlay.html"))
        .with_ipc_handler({
            let pressed = pressed.clone();
            let ready = ready.clone();
            move |message| {
                let body = message.body();
                println!("web {body}");
                if body.starts_with("ready ") {
                    ready.store(true, Ordering::Relaxed);
                }
                if body.starts_with("pointerdown ") {
                    pressed.store(true, Ordering::Relaxed);
                }
            }
        });
    #[cfg(windows)]
    let web = builder.build(&*window).unwrap();
    #[cfg(target_os = "linux")]
    let web = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().unwrap()).unwrap()
    };

    let start = Instant::now();
    let mut loaded = None;
    let mut phase = None;
    let proxy = events.create_proxy();
    std::thread::spawn(move || {
        while proxy.send_event(()).is_ok() {
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    events.run(move |event, _, flow| {
        if matches!(
            event,
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
        ) || start.elapsed().as_secs() >= 25
        {
            *flow = ControlFlow::Exit;
            return;
        }
        *flow = ControlFlow::Wait;
        if !matches!(event, Event::UserEvent(())) {
            return;
        }
        if ready.load(Ordering::Relaxed) {
            let stage = loaded.get_or_insert_with(Instant::now).elapsed().as_secs() / 4;
            if phase != Some(stage) {
                phase = Some(stage);
                pressed.store(false, Ordering::Relaxed);
                match stage {
                    0 => {}
                    1 => window.set_inner_size(LogicalSize::new(640, 400)),
                    2 => web.zoom(1.25).unwrap(),
                    _ => {
                        *flow = ControlFlow::Exit;
                        return;
                    }
                }
                println!("stage {stage}");
            }
        }
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if (config.width, config.height) != (size.width, size.height) {
            config.width = size.width;
            config.height = size.height;
            println!(
                "native {} {} scale {}",
                size.width,
                size.height,
                window.scale_factor()
            );
            surface.configure(&device, &config);
        }
        let frame = match surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                surface.configure(&device, &config);
                return;
            }
            CurrentSurfaceTexture::Occluded | CurrentSurfaceTexture::Timeout => return,
            CurrentSurfaceTexture::Validation => panic!("surface validation"),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        let color = if pressed.load(Ordering::Relaxed) {
            Color {
                r: 1.,
                g: 0.,
                b: 1.,
                a: 1.,
            }
        } else {
            Color {
                r: 0.,
                g: 1.,
                b: 0.,
                a: 1.,
            }
        };
        encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(color),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        queue.submit([encoder.finish()]);
        queue.present(frame);
    });
}
