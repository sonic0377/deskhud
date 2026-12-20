"""Generate assets/app.ico (256x256 PNG + multi-size ICO) for usbmonitor.

Design: dark rounded square (device body) with a mini screen showing three
monitor bars (cyan / lime / amber) — reads well from 16px to 256px.
Usage:  python3 assets/make_icon.py
"""
from pathlib import Path
from PIL import Image, ImageDraw

S = 1024  # supersample then down-scale for anti-aliasing
OUT = Path(__file__).resolve().parent


def main() -> None:
    # vertical gradient background
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    top, bot = (54, 66, 86), (15, 17, 23)
    for y in range(S):
        t = y / (S - 1)
        col = tuple(int(top[i] + (bot[i] - top[i]) * t) for i in range(3)) + (255,)
        gd.line([(0, y), (S, y)], fill=col)

    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=210, fill=255)
    img.paste(grad, (0, 0), mask)

    d = ImageDraw.Draw(img)
    # screen bezel
    d.rounded_rectangle([224, 150, 800, 874], radius=96, fill=(8, 12, 18, 255),
                        outline=(58, 72, 94, 255), width=14)
    # three monitor bars
    bars = [
        (257, 456, (34, 211, 238, 255)),   # cyan
        (447, 330, (132, 204, 22, 255)),   # lime
        (637, 216, (245, 158, 11, 255)),   # amber
    ]
    for y, w, col in bars:
        d.rounded_rectangle([284, y, 284 + w, y + 130], radius=42, fill=col)

    big = img.resize((256, 256), Image.LANCZOS)
    big.save(OUT / "app_256.png")
    big.save(OUT / "app.ico", format="ICO",
             sizes=[(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (24, 24), (16, 16)])
    print("wrote", OUT / "app.ico", (OUT / "app.ico").stat().st_size, "bytes")


if __name__ == "__main__":
    main()
