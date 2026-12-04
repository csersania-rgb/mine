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
PolishedObsidian|231d2d|polished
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


def inclusions(rng, count, stretch=1.0):
    """Periodic crystal grains, their centres and the distance to a grain edge."""
    first = np.full((N, N), np.inf)
    second = first.copy()
    crystal = np.zeros((N, N))
    for cx, cy, shade in rng.uniform(0, 1, (count, 3)):
        dx = ((X / N - cx + 0.5) % 1 - 0.5) * stretch
        dy = ((Y / N - cy + 0.5) % 1 - 0.5) / stretch
        d = np.hypot(dx, dy) * np.sqrt(count)
        closer = d < first
        second = np.where(closer, first, np.minimum(second, d))
        crystal = np.where(closer, shade, crystal)
        first = np.minimum(first, d)
    return crystal, first, second - first


def geology(index, rgb, v, rng, grain, detail, mottling, field):
    x, y = X / N, Y / N
    wave = lambda a: np.sin(2 * np.pi * a)
    if index in (10, 13):
        # Compact clay with rubbed faces, fine drying cracks and iron staining.
        _, _, edge = inclusions(rng, 35, 0.83)
        rgb[:] = (145, 134, 119) if index == 10 else (147, 74, 56)
        v = grain * 1.8 + field(5, 32) * 6 + mottling * 8 - 32 * np.exp(-edge * 55)
    elif index in (11, 46):
        arc = np.hypot(1.2 * wave(x), wave(y + 0.18 * wave(x)))
        if index == 11:
            bands = wave(arc * 0.85 + 0.25 * wave(x + y))
            rgb[:] = (22, 19, 29)
            rgb += np.maximum(0, bands)[..., None] * np.array([41, 20, 61])
            rgb += np.exp(-abs(bands - .22) * 11)[..., None] * np.array([17, 53, 38])
            v = 7 * wave(arc * 4.0) + grain * 0.8
        else:
            _, _, edge = inclusions(rng, 14)
            rgb[:] = (30, 29, 34)
            v = 13 * wave(arc * 1.9) + 26 * np.exp(-edge * 45) + detail * 2
    elif index in (18, 19, 20, 60, 61, 62):
        kind = (index - 18) % 3
        phase = [12*y + .36*wave(x), 6*y + 2*x + .45*wave(2*x+y),
                 10*y + .60*wave(x+y) + .19*wave(3*x)][kind]
        if index >= 60:
            phase = phase * 2 + wave(y)
        v = grain*8 + detail*3 + wave(phase)*8 + 8*(wave(phase*3) > .8)
    elif index in (21, 23, 24, 32):
        if index == 21:
            v = field(3, 61)*18 + wave(26*y + .13*wave(x))*11 + grain*3
        elif index == 23:
            v = field(3, 30)*17 + wave(11*y + .32*wave(2*x))*10 + mottling*8
        elif index == 24:
            shade, _, edge = inclusions(rng, 60, .8)
            v = 32*(shade-.45) + 36*np.exp(-edge*36) + field(4, 35)*5
        else:
            fold = wave(6*y + 1.5*wave(x) + .34*wave(2*x+y))
            v = 5*fold*(0.55 + 0.45*mottling) + field(7,25)*8 + mottling*9 + grain*7
    elif index in (22, 29, 30, 33, 44, 45, 53):
        count={22:76,29:420,30:610,33:800,44:190,45:215,53:180}[index]
        shade, radial, edge = inclusions(rng,count,1.28 if index in (22,45) else 1.)
        if index == 22:
            pebble = radial < np.minimum(.42 + shade*.12, radial+edge-.13)
            colors=np.array([[159,148,132],[91,85,78],[160,120,97],[196,180,158]])
            rgb[:] = (106,98,87)
            rgb[pebble]=colors[(shade[pebble]*4).astype(int)]
            v=grain*5 + detail*4 - 10*radial
        elif index == 53:
            rgb[:] = (74,88,74)
            olivine=(radial < .22+.13*shade) & (edge>.18)
            rgb[olivine]=[138,143,98]
            v=detail*15 + grain*8 - (edge<.06)*14
        elif index == 44:
            rgb[:] = (62,64,65)
            v=detail*4+grain*4-30*np.exp(-radial*radial*26)
        elif index == 33:
            rgb[:] = (195,185,173)
            v=grain*8 + 13*(shade-.4) + 23*np.exp(-edge*19) + mottling*9
        else:
            palettes={29:[[47,46,45],[197,159,146],[209,200,184],[137,140,139]],
                      30:[[50,53,55],[76,79,81],[188,191,184],[220,216,200]],
                      45:[[38,45,44],[52,61,56],[75,81,71],[126,132,119]]}
            rgb[:]=np.array(palettes[index])[(shade*4).astype(int)]
            v=grain*7 + detail*7 - np.exp(-edge*22)*12
    elif index in (25, 26, 27):
        if index==25:
            planes = field(12,12)
            v = np.floor(planes*4)*7 + 26*(abs(wave(x*9 + y*2)) > .96) + grain*2
        elif index==26:
            rgb[:]=(212,207,192)
            v=field(50,4)*12 + 13*wave(48*x+7*y+.45*wave(y)) + grain*2
        else:
            shade, radial, _ = inclusions(rng,180)
            rgb[:]=(125,111,78)
            rgb[(shade>.2)&(radial<.59)]=[225,190,55]
            v=grain*4 + 29*(shade-.5) + detail*6
    elif 35<=index<=43 or 47<=index<=52:
        ore=np.array(rgb[0,0])
        shade,radial,edge=inclusions(rng,60+(index%5)*35, .75+(index%4)*.23)
        hosts={35:(95,92,86),36:(145,104,84),37:(100,89,70),38:(89,91,86),
               39:(150,136,116),40:(133,133,123),41:(143,127,110),42:(172,163,147),
               43:(119,116,112),47:(78,91,75),48:(85,84,82),49:(76,81,78),
               50:(81,84,87),51:(129,117,104),52:(79,98,81)}
        rgb[:]=hosts[index]
        if index in (38,42,43,49):
            mask=abs(mottling + .19*detail) < {38:.21,42:.062,43:.10,49:.07}[index]
        elif index==37:
            mask=(mottling>.03)&(radial<.72)
            ore=ore[None,None,:]+wave(radial*4)[...,None]*np.array([14,29,18])
        elif index in (40,50):
            mask=(field(12,12)>.14)&(shade>.49)
        elif index in (36,51):
            mask=(mottling*.8+detail*.3)>.05
        else:
            mask=(shade>.40)&(radial<(.26 if index==52 else .50))
        rgb[mask]=np.broadcast_to(ore,rgb.shape)[mask]
        v=detail*9 + grain*5 + mask*(shade*30-10 + 23*np.exp(-edge*36))
    return rgb, v


def tile(index, base, style):
    rng = np.random.default_rng(1741 + index)

    def field(w, h):
        grid = rng.uniform(-1, 1, (h,w))
        px, py = X*w/N, Y*h/N
        ix, iy = px.astype(int), py.astype(int)
        u, v = px-ix, py-iy
        u, v = u*u*(3-2*u), v*v*(3-2*v)
        return ((1-v)*((1-u)*grid[iy,ix]+u*grid[iy,(ix+1)%w])
                + v*((1-u)*grid[(iy+1)%h,ix]+u*grid[(iy+1)%h,(ix+1)%w]))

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
    rgb, v = geology(index, rgb, v, rng, grain, detail, mottling, field)
    result = Image.fromarray(
        np.clip(rgb + v[:, :, None], 0, 255).astype(np.uint8)
    ).convert("RGBA")
    draw = ImageDraw.Draw(result)
    if style in ("needles", "leaves"):
        result.putalpha(0)
        # Overlapping twigs with paired needles or folded broad leaves.
        for _ in range(57 if style=="leaves" else 64):
            px, py = rng.integers(0, N, 2)
            angle=rng.uniform(0,2*np.pi)
            tangent=np.array([np.cos(angle),np.sin(angle)])
            normal=np.array([-tangent[1],tangent[0]])
            length=rng.uniform(20,38)
            for ox in (-N,0,N):
                for oy in (-N,0,N):
                    root=np.array([px+ox,py+oy])
                    if np.any(root < -36) or np.any(root > N+36): continue
                    draw.line([tuple(root),tuple(root+tangent*length)], fill=(66,65,39,255))
                    for j in range(2,9):
                        stem=root+tangent*length*j/10
                        for sign in (-1,1):
                            tip=stem+tangent*5+normal*sign*(13-j*.55)
                            light=int(rng.integers(4,24))
                            color=(57+light,84+light,47+light//2,255)
                            if style=="needles":
                                draw.line([tuple(stem),tuple(tip)],fill=color,width=2)
                            else:
                                mid=(stem+tip)*.5
                                draw.polygon([tuple(stem),tuple(mid+tangent*3.6),tuple(tip),tuple(mid-tangent*3.8)], fill=color)
                                draw.polygon([tuple(stem),tuple(mid+tangent*3.6),tuple(tip)], fill=(color[0]+10,color[1]+9,color[2]+3,255))
    return result


def atlas():
    sheet = Image.new("RGBA", (1024, 1024))
    tiles = [tile(i, *row.split("|")[1:]) for i, row in enumerate(MATERIALS)]
    # Each transparent card carries a whole tuft. Bent ribbons widen near the base.
    grass = Image.new("RGBA",(N,N),(88,105,60,0))
    brush = ImageDraw.Draw(grass)
    rng = np.random.default_rng(419)
    # Leave space around the tuft so repeated, filtered samples at its top
    # cannot pick up the opaque roots from the opposite edge of the tile.
    root_y = N-8
    for i in range(46):
        x = rng.uniform(8,N-8)
        tip = np.clip(x+(x-N/2)*.22+rng.normal(0,10),4,N-5)
        y = rng.uniform(8,71)
        mid = x*.70+tip*.30
        width = rng.uniform(1.7,3.6)
        tone = int(rng.integers(-14,24))
        middle_y = (root_y+y)*.5
        brush.polygon([(x-width,root_y),(mid-width*.6,middle_y),(tip,y),
                       (mid+width*.6,middle_y),(x+width,root_y)],fill=(78+tone,102+tone,48+tone//2,255))
        brush.line([(mid,middle_y),(tip,y)],fill=(99+tone,123+tone,57+tone//2,255))
    tiles.append(grass)
    tiles.append(tile(57, "d6b787", "rings"))
    tiles += [tile(58,"839951","grass"),tile(59,"90a15a","grass")]
    tiles += [tile(60+i, MATERIALS[18+i].split("|")[1],"sandstone") for i in range(3)]
    snowy=np.random.default_rng(19).normal(0,2,(N,N,1)) + (1.3*np.sin(2*np.pi*(X+Y)/N))[...,None]
    tiles[60]=Image.fromarray(np.uint8(np.array([224,232,237])+snowy)).convert("RGBA")
    tone, _, edge=inclusions(np.random.default_rng(94),19,1.1)
    rough=np.random.default_rng(512).normal(0,3,(N,N))
    cobble=105+24*tone+rough-48*np.exp(-edge*10)
    tiles[61]=Image.fromarray(np.uint8(cobble[...,None]*np.array([1.02,1.,.96]))).convert("RGBA")
    crust = np.random.default_rng(515).normal(0,2,(N,N)) + 3*np.sin(2*np.pi*(3*Y/N + .4*np.sin(2*np.pi*X/N)))
    tiles[62]=Image.fromarray(np.uint8(np.array([197,213,224])+crust[...,None])).convert("RGBA")
    strip=Image.open(Path(__file__).with_name("mineral-scan.png")).convert("RGB")
    for i,index in enumerate([37,44,27]):
        patch=np.array(strip.crop((i*N,0,(i+1)*N,N)),dtype=float)
        if index==44:
            grey=patch @ np.array([.299,.587,.114])
            patch=np.clip(grey[...,None]*np.array([.96,.99,1.03]),0,255)
        for axis in (0,1):
            edge=np.swapaxes(patch,0,axis)
            mid=(edge[0]+edge[-1])*0.5
            for n in range(6):
                weight=(6-n)/6
                edge[n]=edge[n]*(1-weight)+mid*weight
                edge[-1-n]=edge[-1-n]*(1-weight)+mid*weight
        tiles[index]=Image.fromarray(patch.astype(np.uint8)).convert("RGBA")
    for i, img in enumerate(tiles):
        x, y = i % 8, i // 8
        sheet.paste(img, (x * N, y * N))
        sheet.paste(
            img.resize((16, 16), Image.Resampling.BOX), (896 + x * 16, 896 + y * 16)
        )
    return sheet


if __name__ == "__main__":
    atlas().save(Path(__file__).with_name("terrain.png"))
