"""Exercise the actual renderer with the preview binary. Requires Pillow."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from PIL import Image, ImageChops


def render(args, scene, *options):
    result = subprocess.run(
        [str(args.binary.resolve()), "--scene", scene, *options],
        env={**os.environ, "RUNE_GPU_LOG": "1"}, check=True,
        stderr=subprocess.STDOUT, stdout=subprocess.PIPE, text=True,
    )
    gpu = next((line for line in result.stdout.splitlines() if 'rune: GPU "' in line), None)
    if args.require_gpu and not gpu:
        raise SystemExit("No GPU backend detected.\n" + result.stdout)
    print(scene, options[0], gpu or "CPU")


def check(image, left, top, color, label, side=32):
    scale = image.width / 764
    box = [round(coord * scale) for coord in (left, top, left + side, top + side)]
    crop = image.crop(box).convert("RGB")
    hits = sum(n for n, rgb in crop.getcolors(crop.width * crop.height)
               if max(abs(a - b) for a, b in zip(rgb, color)) < 12)
    if hits < crop.width * crop.height * 0.25:
        raise SystemExit(f"{label} missing at {box} ({hits} matching pixels)")


def check_transitions(args, temp):
    events = [
        dict(type="click", x=731, y=81, t=.04, hold=.035),  # settings
        dict(type="click", x=720, y=30, t=.49, hold=.035),  # back
    ]
    for i, dy in enumerate(([-40] * 6 + [40] * 6) * 2):
        events.append(dict(type="wheel", x=420, y=140, dy=dy, notch=True,
                           precise=False, t=.9 + i * .015))
    script = temp / "events.json"
    script.write_text(json.dumps(events), encoding="utf-8")
    render(args, "icons", "--script", script, "--scale", "1", "--fps", "20",
           "--frames", "30", "--out", temp)
    for i in range(30):
        frame = temp / f"frame_{i:04}.png"
        with Image.open(frame) as image:
            # Leaked atlas samples can be tinted or blended behind toolbar text.
            r, g, b = image.convert("RGB").split()
            mask = ImageChops.subtract(ImageChops.darker(r, b), g).point(
                lambda value: 255 if value > 64 else 0)
            for left, right in ((14, 32), (199, 231)):
                mask.paste(0, (left, 104, right, 460))
            if box := mask.getbbox():
                raise SystemExit(f"{frame.name}: {mask.histogram()[255]} magenta pixels "
                                 f"outside icon columns at {box}")
            # Guard against an ignored script or missing images after navigation.
            if i == 8:
                check(image, 335, 202, (36, 157, 133), "smart tab toggle", 8)
            if i == 20:
                check(image, 199, 182, (240, 35, 193), "app after scrolling down")
            if i == 29:
                check(image, 199, 182, (255, 205, 101), "folder after scrolling up")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--require-gpu", action="store_true")
    args = parser.parse_args()
    with TemporaryDirectory() as temp:
        for scene in ("icons", "folders"):
            snap = Path(temp) / f"{scene}.png"
            render(args, scene, "--snap", snap)
            with Image.open(snap) as image:
                folder = (255, 205, 101)
                pixel = (240, 35, 193)
                if scene == "folders":
                    for top in (126, 182):
                        check(image, 54, top, folder, "Explorer")
                else:
                    for i in range(6):
                        check(image, 199, 126 + 56 * i, folder if i == 1 else pixel, f"row {i+1}")
                    check(image, 14, 147, pixel, "sidebar app", 18)
                    check(image, 14, 186, folder, "sidebar folder", 18)
        check_transitions(args, Path(temp))


if __name__ == "__main__":
    main()
