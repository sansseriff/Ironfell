"""Test a private, GPU-backed Wayland display without touching the login session."""

from pathlib import Path
import io
import os
import subprocess as sp
import sys
import tempfile
import time
from PIL import Image


def run():
    with tempfile.TemporaryDirectory() as runtime:
        env = dict(
            os.environ,
            XDG_RUNTIME_DIR=runtime,
            GDK_BACKEND="wayland",
            WLR_BACKENDS="headless",
            WLR_RENDERER="vulkan",
            WLR_RENDER_DRM_DEVICE=os.getenv(
                "WLR_RENDER_DRM_DEVICE", "/dev/dri/renderD128"
            ),
        )
        for key in (
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "SWAYSOCK",
            "DBUS_SESSION_BUS_ADDRESS",
        ):
            env.pop(key, None)
        try:
            sp.run(
                [
                    "dbus-run-session",
                    "--",
                    sys.executable,
                    "-c",
                    "from linux import nested; nested()",
                ],
                env=env,
                check=True,
            )
        finally:
            # Wait for the private bus's document portal to unmount.
            for _ in range(100):
                if not os.path.ismount(Path(runtime) / "doc"):
                    break
                time.sleep(0.05)


def nested():
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    config = runtime / "trial.conf"
    config.write_text("""output * mode 1920x1080
xwayland disable
default_border none
for_window [title="TD10 overlay trial"] floating enable, move position center
""")
    sway = sp.Popen(["sway", "--unsupported-gpu", "-c", config])
    try:
        for _ in range(100):
            assert sway.poll() is None
            ipc = list(runtime.glob(f"sway-ipc.*.{sway.pid}.sock"))
            display = [p for p in runtime.glob("wayland-*") if p.is_socket()]
            if ipc and display:
                break
            time.sleep(0.05)
        os.environ.update(SWAYSOCK=str(ipc[0]), WAYLAND_DISPLAY=display[0].name)
        with (
            sp.Popen(["target/pointer"], stdin=sp.PIPE, stdout=sp.PIPE) as mouse,
            sp.Popen(["wtype", "-s", "36000"]) as keyboard,
        ):
            try:
                assert mouse.stdout.readline() == b"ready\n"
                for scale in (1, 2):
                    msg(f"output HEADLESS-1 scale {scale}")
                    trial(scale)
            finally:
                keyboard.terminate()
    finally:
        sway.terminate()
        sway.wait(timeout=5)


def msg(command):
    sp.run(["swaymsg", "-q", command], check=True)


def shot():
    return Image.open(io.BytesIO(sp.check_output(["grim", "-"]))).convert("RGB")


def trial(scale):
    log = Path(f"gpu-{scale}.log")
    with log.open("w") as out:
        proc = sp.Popen(["target/debug/overlay-trial"], stdout=out, stderr=out)
    try:
        for stage in range(3):
            until = time.monotonic() + 12
            while f"stage {stage}" not in log.read_text():
                if proc.poll() is not None or time.monotonic() > until:
                    raise RuntimeError("no stage " + str(stage))
                time.sleep(0.05)
            time.sleep(0.9)
            before = shot()
            left, top, right, bottom = before.getbbox()
            width, height = right - left, bottom - top
            print(
                "scale",
                scale,
                "stage",
                stage,
                "bounds",
                left,
                top,
                width,
                height,
                flush=True,
            )

            def sample(frame):
                return [
                    frame.getpixel((left + width * k // 8, top + height // 2))
                    for k in (1, 5, 7)
                ]

            x, y = (left + width // 4) // scale, (top + height // 2) // scale
            msg(f"seat seat0 cursor set {x} {y}")
            time.sleep(0.15)
            msg("seat seat0 cursor press button1")
            msg("seat seat0 cursor release button1")
            sp.run(["wtype", "a"], check=True)
            time.sleep(0.5)
            a, b = sample(before), sample(shot())
            print(stage, "before", a, "after", b, flush=True)
            assert a[0] == (0, 255, 0) and b[0] == (255, 0, 255)
            assert a[2] == b[2] == (0, 0, 255)
            # Half red over green, then magenta. Allow linear or sRGB composition.
            assert (
                126 <= a[1][0] <= 190 and abs(a[1][0] - a[1][1]) <= 2 and a[1][2] == 0
            )
            assert b[1][:2] == (255, 0) and abs(b[1][2] - a[1][1]) <= 2
            rows = log.read_text().split(f"stage {stage}")[-1].splitlines()
            down = next(t.split() for t in rows if t.startswith("web pointerdown"))
            w, h, dpr, px, py = map(float, down[2:7])
            assert abs(w * dpr - width) <= 1 and abs(h * dpr - height) <= 1
            assert abs(px * dpr - width / 4) <= 1 and abs(py * dpr - height / 2) <= 1
            assert dpr == scale * (1.25 if stage == 2 else 1)
            assert any("web keydown" in t and " a true" in t for t in rows)
            assert "true" in down and any(
                "web pointerup" in t and " true " in t for t in rows
            )
            assert (width, height) == (
                (640 * scale, 400 * scale) if stage else (480 * scale, 320 * scale)
            )
        assert proc.wait(timeout=8) == 0
        assert "DiscreteGpu" in log.read_text() or "IntegratedGpu" in log.read_text()
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait()
        print(log.read_text(), flush=True)


if __name__ == "__main__":
    run()
