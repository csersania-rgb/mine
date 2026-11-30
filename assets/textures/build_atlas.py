"""Build MINE's 128-pixel material tiles. Requires Pillow and NumPy."""

from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw

MATERIALS = """Grass|889c54|grass
Turf|886549|turf
Dirt|89684e|earth
Stone|8c9090|grain
Sand|d7c599|powder
Bark|83694f|bark
Rings|ba986e|rings
Needles|496f52|needles
Planks|b28f65|planks
Sea|689c9f|water
Clay|a58a76|earth
Driftwood|a69a7f|bark
Stream|588b80|water
RedClay|ab5539|earth
Moss|4b6940|moss
Silt|635c49|earth
Limestone|ada995|bedding
Chalk|deddd0|powder
YellowSandstone|cda460|sandstone
OchreSandstone|b97545|sandstone
RedSandstone|9a5443|sandstone
Shale|505d64|bedding
Conglomerate|8f8076|pebbles
Lignite|534030|coal
Coal|303135|coal
Halite|d8bdb2|crystal
Gypsum|d4cdbd|vein
Sulfur|cbb249|crystal
Oil|312e32|oil
Granite|aa8d82|grain
Diorite|909394|grain
Andesite|7c7876|grain
Gneiss|92878a|fold
Quartzite|bbafa8|grain
Marble|dad6c8|vein
Magnetite|44464c|ore
Hematite|a04936|ore
Malachite|3f916c|ore
Chalcopyrite|ad9751|ore
Cassiterite|79604c|ore
Galena|9394a3|ore
Sphalerite|9c7049|ore
Gold|d9b358|ore
Silver|c7cbd0|ore
Basalt|54565b|grain
Gabbro|4c5554|grain
Obsidian|363340|glass
Nickel|989378|ore
Cobalt|8c8290|ore
Platinum|b4b6aa|ore
Titanium|565767|ore
Uranium|454334|ore
Diamond|b5d6df|ore
Kimberlite|61796e|pebbles
BirchLog|d2c8af|birch
OakLeaves|698052|leaves""".splitlines()
N = 128
Y, X = np.mgrid[:N, :N]


def tile(index, base, style):
    rng = np.random.default_rng(1741 + index)

    def field(w, h):
        coarse = Image.fromarray(rng.integers(0, 256, (h, w), dtype=np.uint8))
        return (
            np.asarray(coarse.resize((N, N), Image.Resampling.BICUBIC)).astype(float)
            / 128
            - 1
        )

    grain = field(128, 128)
    mottling = field(9, 9)
    detail = field(32, 32)
    v = grain * 5 + detail * 7 + mottling * 9
    color = np.array(list(bytes.fromhex(base)), dtype=float)
    rgb = np.broadcast_to(color, (N, N, 3)).copy()
    if style in ("grain", "crystal", "ore", "pebbles"):
        crystals = field(44, 40)
        v += np.where(crystals > 0.39, 25, np.where(crystals < -0.40, -26, 0))
    if style in ("sandstone", "fold", "bedding", "coal", "vein"):
        bend = field(4, 6) * (11 if style in ("fold", "vein") else 3)
        wave = np.sin(
            (Y + bend + X * (0.3 if style in ("fold", "vein") else 0.08)) * 0.49
        )
        v += wave * 7 - (wave > 0.89) * 11
        if style == "vein":
            v -= np.exp(-abs(mottling + 0.2 * detail) * 15) * 50
    if style in ("water", "oil"):
        v = field(5, 36) * 8 + field(18, 42) * 5
    if style in ("grass", "moss", "needles", "leaves"):
        v += field(55, 29) * 13
        rgb[:, :, 1] += mottling * 3
    if style in ("bark", "birch"):
        furrow = np.sin(X * 0.62 + field(6, 5) * 3)
        v += field(32, 5) * 13 - (furrow > 0.67) * 15
        if style == "birch":
            v -= (field(7, 53) > 0.54) * 77
    if style == "rings":
        radius = np.hypot(X - 61, Y - 68) + mottling * 2
        v += np.sin(radius * 0.91) * 12 - (np.sin(radius * 0.91) > 0.86) * 12
    if style == "planks":
        v += field(4, 42) * 12
        v -= ((Y % 32 < 2) | ((X + Y // 32 * 41) % 127 < 2)) * 36
    if style == "glass":
        v += field(4, 3) * 13
    if style == "turf":
        edge = 25 + np.sin(X * 0.12) * 4 + field(20, 1) * 9
        rgb[Y < edge] = [134, 150, 80]
    if style == "ore":
        mask = mottling * 0.54 + field(24, 22) * 0.42 + grain * 0.12
        rgb[:] = [86, 83, 80]
        rgb[mask > 0.23] = color
        v += (mask > 0.48) * 24
    result = Image.fromarray(
        np.clip(rgb + v[:, :, None], 0, 255).astype(np.uint8)
    ).convert("RGBA")
    draw = ImageDraw.Draw(result)
    if style == "pebbles":
        for _ in range(135):
            x, y = rng.integers(-5, N, 2)
            size = int(rng.integers(2, 10))
            c = tuple(np.clip(color + rng.integers(-36, 40, 3), 0, 255).astype(int))
            draw.ellipse(
                (x, y, x + size, y + size * 0.65),
                fill=c,
                outline=tuple(max(0, k - 17) for k in c),
            )
    if style in ("needles", "leaves"):
        for _ in range(245):
            x, y = rng.integers(0, N, 2)
            if style == "leaves":
                draw.ellipse((x, y, x + 4, y + 3), fill=(0, 0, 0, 0))
            else:
                draw.line((x, y, x + 3, y + 4), fill=(0, 0, 0, 0), width=2)
    return result


def atlas():
    sheet = Image.new("RGBA", (1024, 1024))
    tiles = [tile(i, *row.split("|")[1:]) for i, row in enumerate(MATERIALS)]
    grass = Image.new("RGBA", (N, N))
    draw = ImageDraw.Draw(grass)
    rng = np.random.default_rng(767)
    for _ in range(65):
        x = int(rng.integers(8, 119))
        tip = x + int(rng.integers(-24, 25))
        h = int(rng.integers(30, 120))
        width = int(rng.integers(2, 5))
        green = int(rng.integers(0, 40))
        draw.polygon(
            [(x - width, 127), (x + width, 127), (tip, 127 - h)],
            fill=(68 + green, 95 + green, 47 + green // 2, 255),
        )
    tiles.append(grass)
    tiles.append(tile(57, "d6b787", "rings"))
    for i, img in enumerate(tiles):
        x, y = i % 8, i // 8
        sheet.paste(img, (x * N, y * N))
        sheet.paste(
            img.resize((16, 16), Image.Resampling.BOX), (896 + x * 16, 896 + y * 16)
        )
    return sheet


if __name__ == "__main__":
    atlas().save(Path(__file__).with_name("terrain.png"))
