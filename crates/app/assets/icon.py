"""Draws the icon: the rune for R with a terminal's block caret at its foot."""

from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
S = 1024
BASALT, CHALK, AMBER = "#23262E", "#E6E4DC", "#F2B544"


def draw(small: bool) -> Image.Image:
    im = Image.new("RGBA", (S, S))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, S - 1, S - 1), radius=190, fill=BASALT)
    # Straight cuts only, the way runes were carved. Small sizes get thicker.
    t = 16 if small else 0
    left, stem, bottom = 236, 340 + t, 834
    d.rectangle((left, 190, stem, bottom), fill=CHALK)
    d.polygon(((stem, 190), (640 + t, 400), (stem, 610)), fill=CHALK)
    d.polygon(((stem, 318 + t), (462, 400), (stem, 482 - t)), fill=BASALT)
    d.polygon(((stem, 500), (430 + t, 500), (640 + t, bottom), (506 - t, bottom), (stem, 588 + t)), fill=CHALK)
    d.rectangle((708, 610, 852, bottom), fill=AMBER)
    return im


big, small = draw(False), draw(True)
sizes = [256, 128, 64, 48, 32, 24, 16]
frames = [(small if s <= 32 else big).resize((s, s), Image.LANCZOS) for s in sizes]
frames[0].save(HERE / "icon.ico", append_images=frames[1:], sizes=[(s, s) for s in sizes])
(HERE / "icon.rgba").write_bytes(big.resize((64, 64), Image.LANCZOS).tobytes())
big.resize((256, 256), Image.LANCZOS).save(HERE / "icon.png")
