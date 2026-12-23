# TD-10.4 · Desktop overlay trial

This standalone Cargo workspace exercises the Tao window and Wry webview
used by Tauri. It has no editor or document dependencies. Run it from this
directory on the target system with Rust nightly-2026-07-15.

The webview covers the whole client area. The left half is clear, the next
quarter half red and the right quarter opaque blue. Pressing the clear
region tells the host to change the wgpu clear colour from green to magenta.
The window starts at 480×320 logical pixels, requests 640×400 after four
seconds, sets web zoom to 125% after eight and closes after twelve. Each
stage resets the colour. The drivers check the three sampled colours before
and after the press, hardware adapter, dimensions, zoom, pointer mapping,
release, key delivery and process exit. Keep the window unobscured on Windows.

## Windows 11

Use the MSVC toolchain with Windows SDK and the WebView2 runtime. In an
interactive PowerShell on the signed-in desktop run

```powershell
cargo +nightly-2026-07-15 build --locked
.\windows.ps1
```

The driver posts input messages to the child of the trial window under
the test point. It never moves the desktop pointer. See native.log for
the native and CSS sizes. The visual viewport can extend two physical
pixels past the client area at fractional scale. The test checks pointer
mapping to within one physical pixel and leaves edge alignment open.

## Ubuntu Wayland

Install the Vulkan driver and grant the test user access to its render node.
Use the GTK 3 and WebKitGTK 4.1 development packages. For the automated
test on Ubuntu 26.04 use

```sh
sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev \
  libdbus-1-dev libwayland-dev libwayland-bin curl dbus-daemon sway grim wtype python3-pil
cargo +nightly-2026-07-15 build --locked
sh pointer.sh
python3 linux.py
```

The helper verifies the upstream virtual-pointer protocol XML by SHA-256.
The driver starts a private D-Bus session and a headless Sway compositor
with Vulkan. Set WLR_RENDER_DRM_DEVICE if the GPU uses another render node
than /dev/dri/renderD128. Virtual input and screenshots stay inside this
display. It runs the trial at 1× and 2× and writes gpu-1.log and gpu-2.log.
To check visually in a GNOME Wayland session run
`GDK_BACKEND=wayland target/debug/overlay-trial` and click the left half.

GTK keeps its window surface. Vulkan presents to a separate Wayland
subsurface below it with an empty input region. The probe owns one window
until process exit. A shipping host needs explicit subsurface teardown,
monitor scale transitions and window recreation. The X11 path is a failing
control that presents directly to GTK's XID.
