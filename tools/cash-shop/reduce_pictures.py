"""Writes the reduced copies of the web shop's product pictures that the server prefers to the originals.

Usage: python -I reduce_pictures.py <shop folder>   (the server's `web_shop_dir`; needs Pillow)

For every picture `images/products/<name>` it writes `images/products/small/<name>.webp`, at most 400 pixels
wide (never enlarged), an animation with all its frames. A copy that is newer than its original stays, so
a second run only does what is new. The originals are not changed. Both folders are the publisher's
pictures: git-ignored, never committed (K203). docs/phase-4/web-shop.md section 3.
"""

import os
import sys

from PIL import Image, ImageSequence

WIDTH = 400
QUALITY = 80
KINDS = (".png", ".jpg", ".jpeg", ".gif", ".webp")


def reduced(frame):
    """One frame, at most WIDTH pixels wide, with its transparency."""
    frame = frame.convert("RGBA")
    if frame.width <= WIDTH:
        return frame
    height = max(1, round(frame.height * WIDTH / frame.width))
    return frame.resize((WIDTH, height), Image.Resampling.LANCZOS)


def write(source, target):
    # Written beside the target and renamed, so the server never sends half a file.
    partial = target + ".partial"
    with Image.open(source) as picture:
        if getattr(picture, "is_animated", False):
            frames, durations = [], []
            for frame in ImageSequence.Iterator(picture):
                frames.append(reduced(frame))
                durations.append(frame.info.get("duration", 100))
            frames[0].save(
                partial, "WEBP", quality=QUALITY, save_all=True, append_images=frames[1:],
                duration=durations, loop=0,
            )
        else:
            reduced(picture).save(partial, "WEBP", quality=QUALITY)
    os.replace(partial, target)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    folder = os.path.join(sys.argv[1], "images", "products")
    small = os.path.join(folder, "small")
    os.makedirs(small, exist_ok=True)
    done = kept = before = after = 0
    failed = []
    for name in sorted(os.listdir(folder)):
        source = os.path.join(folder, name)
        if not os.path.isfile(source) or not name.lower().endswith(KINDS):
            continue
        target = os.path.join(small, name + ".webp")
        if os.path.isfile(target) and os.path.getmtime(target) > os.path.getmtime(source):
            kept += 1
        else:
            try:
                write(source, target)
                done += 1
            except (OSError, ValueError) as error:
                failed.append(f"{name}: {error}")
                continue
        before += os.path.getsize(source)
        after += os.path.getsize(target)
    print(f"{done} written, {kept} kept, {before / 1e6:.1f} MB -> {after / 1e6:.1f} MB")
    for line in failed:
        print(f"not reduced: {line}", file=sys.stderr)
    sys.exit(1 if failed or not done + kept else 0)


if __name__ == "__main__":
    main()
