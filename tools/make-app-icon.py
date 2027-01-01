"""Reproduce the window PNG and multi-resolution Windows ICO from the approved artwork."""
from pathlib import Path
from PIL import Image

assets = Path(__file__).resolve().parents[1] / "assets" / "icon"
sizes = [(n, n) for n in (16, 24, 32, 48, 64, 128, 256)]
with Image.open(assets / "KuroSense-dpad-soft.png") as original:
    rgba = original.convert("RGBA")
    if rgba.size != (1024, 1024):
        raise ValueError("Expected the approved 1024 x 1024 artwork")
    rgba.save(assets / "KuroSense.ico", format="ICO", sizes=sizes)
    rgba.resize((128, 128), Image.Resampling.LANCZOS).save(
        assets / "KuroSense-window.png", format="PNG"
    )
with Image.open(assets / "KuroSense.ico") as icon:
    assert set(icon.ico.sizes()) == set(sizes)
    for size in sizes:
        frame = icon.ico.getimage(size)
        assert frame.mode == "RGBA" and frame.size == size
        assert frame.getpixel((0, 0))[3] <= 3
print("Verified", ", ".join(str(n) for n, _ in sizes), "pixel icon sizes")
