"""Exercise the actual renderer with the preview binary. Requires Pillow."""
import argparse
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from PIL import Image


def check(image, left, top, color, label, side=32):
    scale = image.width / 764
    box = [round(coord * scale) for coord in (left, top, left + side, top + side)]
    crop = image.crop(box).convert("RGB")
    hits = sum(n for n, rgb in crop.getcolors(crop.width * crop.height)
               if max(abs(a - b) for a, b in zip(rgb, color)) < 12)
    if hits < crop.width * crop.height * 0.25:
        raise SystemExit(f"{label} missing at {box} ({hits} matching pixels)")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--require-gpu", action="store_true")
    args = parser.parse_args()
    with TemporaryDirectory() as temp:
        for scene in ("icons", "folders"):
            snap = Path(temp) / f"{scene}.png"
            result = subprocess.run(
                [str(args.binary.resolve()), "--scene", scene, "--snap", str(snap)],
                env={**os.environ, "RUNE_GPU_LOG": "1"}, check=True,
                stderr=subprocess.STDOUT, stdout=subprocess.PIPE, text=True,
            )
            gpu = next((line for line in result.stdout.splitlines() if 'rune: GPU "' in line), None)
            if args.require_gpu and not gpu:
                raise SystemExit("No GPU backend detected.\n" + result.stdout)
            print(scene, gpu or "CPU")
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


if __name__ == "__main__":
    main()
