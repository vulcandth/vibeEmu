"""Static pixel art for the home page. The passenger and gulls are Cloudrise sprites."""
from collections import defaultdict
from html import escape
from math import sqrt
from pathlib import Path
from random import Random
import re


def svg(width, height, shapes, title):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
        f'viewBox="0 0 {width} {height}" shape-rendering="crispEdges">'
        f'<title>{escape(title)}</title>' + "".join(shapes) + '</svg>\n'
    )


def sprite(rows, shades, x, y, scale=1):
    colors = defaultdict(list)
    for top, row in enumerate(rows):
        for run in re.finditer(r"([1-9])\1*", row):
            color = shades[int(run.group(1)) - 1]
            colors[color].append(f'M{run.start()} {top}h{len(run[0])}v1H{run.start()}Z')
    parts = [f'<g transform="translate({x} {y}) scale({scale})">']
    for color, paths in colors.items():
        parts.append(f'<path fill="#{color}" d="{"".join(paths)}"/>')
    return "".join(parts) + "</g>"


# Hand-lettered title. The two steps below the baseline give it the same
# silhouette as the islands in the foreground.
GLYPHS = {
    "v": ["000000000", "000000000", "000000000", "111000111",
          "111000111", "111000111", "011101110", "011101110", "001111100", "000111000"],
    "i": ["111", "111", "000", "111", "111", "111", "111", "111", "111", "111"],
    "b": ["11100000", "11100000", "11100000", "11111110",
          "11111111", "11100111", "11100111", "11100111", "11111111", "11111110"],
    "e": ["00000000", "00000000", "00000000", "01111110",
          "11111111", "11100111", "11111111", "11100000", "11111110", "01111110"],
    "E": ["11111111", "11111111", "11100000", "11100000",
          "11111110", "11111110", "11100000", "11100000", "11111111", "11111111"],
    "m": ["00000000000", "00000000000", "00000000000", "11111011110",
          "11111111111", "11101110111", "11101110111", "11101110111", "11101110111", "11101110111"],
    "u": ["00000000", "00000000", "00000000", "11100111",
          "11100111", "11100111", "11100111", "11100111", "11111111", "01111111"],
}


def title():
    letters = ["0".join(GLYPHS[c][line] for c in "vibeEmu") for line in range(10)]
    return svg(len(letters[0])*4+2, 45, [
        sprite(letters, ["fff0c0"], 2, 5, 4),
        sprite(letters, ["ed6774"], 1, 3, 4),
        sprite(letters, ["282041"], 0, 0, 4),
    ], "vibeEmu")


def coast(source: Path):
    """Panorama designed around the cartridge's 40×64 balloon."""
    parts = []
    rand = Random(701)
    def rect(x, y, w, h, color):
        if w > 0 and h > 0:
            parts.append(f'<path fill="#{color}" d="M{x} {y}h{w}v{h}H{x}Z"/>')

    def bank(y, tone, left, right, seed):
        # Contour points define the shoreline. Use whole pixels at each step.
        rng = Random(seed)
        points = sorted(left + right)
        bars = []
        for (x1, h1), (x2, h2) in zip(points, points[1:]):
            for x in range(x1, x2):
                top = round(h1 + (h2 - h1) * (x-x1)/(x2-x1))
                if top > 0:
                    top += rng.choice([0, 0, 0, 0, 1])
                    bars.append(f'M{x} {y}v-{top}h1V{y}Z')
        parts.append(f'<path fill="#{tone}" d="{"".join(bars)}"/>')

    def cloud(x, y, w, color, light):
        spans = [(0, w), (4, w-9), (9, w-14), (12, w-21)]
        for i, (l, r) in enumerate(spans):
            rect(x+l, y-i, r-l, 1, color)
        for center, height in [(w*0.35, 6), (w*0.57, 9), (w*0.77, 5)]:
            center = x+int(center)
            for i in range(height):
                wide = round(sqrt(height*height-i*i)*1.2)
                rect(center-wide, y-i, 2*wide, 1, light if i >= height-1 else color)
        rect(x-7, y+2, w//3, 1, color)
        rect(x+w+1, y, 7, 1, color)
        rect(x+w//2, y+1, w//4, 1, light)

    def pine(x, bottom, height, color):
        rect(x, bottom-height, 1, height, color)
        for r in range(1, height-2):
            a = (r+2)//4 if (r%4) else r//5
            rect(x-a, bottom-height+r, a*2+1, 1, color)

    # Sky. Quiet space at left is reserved for the heading.
    for y, color in [(0,"c2c2f5"),(15,"c4c1f4"),(25,"cec0f0"),(33,"d9bfed"),
                     (42,"e7bde6"),(50,"f4bfdc"),(58,"ffc1cf"),(65,"ffc1c1"),
                     (72,"ffc3b3"),(78,"ffc8a8"),(84,"ffce9f"),(91,"ffd49d"),
                     (99,"ffdb98"),(105,"ffe29b")]:
        rect(0, y, 600, 111-y, color)
    for x, y, z in [(118,26,1),(92,10,0),(155,11,0),(266,18,0),(297,28,2),
                    (320,10,0),(336,35,0),(346,16,1),(397,12,0),(418,31,1),
                    (460,14,2),(486,23,0),(518,32,1),(219,6,0),(274,48,1)]:
        rect(x-z, y, 1+2*z, 1, 'fff8de')
        rect(x, y-z, 1, 1+2*z, 'fff8de')
    cloud(44,46,56,'f4d1e6','ffe1e9')
    cloud(70,69,41,'ffdcce','ffe3d3')
    cloud(283,59,54,'ffdadc','ffe4df')
    cloud(302,76,36,'ffe0cc','ffe6cb')
    cloud(451,43,68,'fbd7e1','ffe4e1')
    cloud(412,57,51,'ffdecc','ffebd6')
    cloud(509,82,66,'ffe6bd','ffecc9')
    cloud(8,95,55,'ffddb9','ffe9cc')

    # Sun and scattered illuminated streaks.
    for row in range(-28,29):
        half = round(sqrt(28.15**2-row**2))
        rect(423-half, 84+row, half*2, 1, 'fff9c0')
    for x,y,w in [(370,86,35),(393,89,24),(433,77,40),(443,80,33),(410,97,39),
                  (434,101,63),(48,99,83),(86,102,62),(115,105,49),(268,84,30),
                  (289,87,42),(497,92,37),(508,95,16),(374,106,34)]:
        rect(x,y,w,1,'ffcea7' if 395<=x<450 else 'fff0c3')

    # Islands and the line of light on the sea.
    bank(112, 'd887a8',[(0,30),(52,22),(66,26),(110,10),(140,12),(155,9),(177,11),
                   (203,5),(231,6),(270,2),(303,7),(318,3),(333,6),(352,0)],
         [(390,0),(407,2),(422,0),(437,1),(466,9),(475,7),(514,20),(552,16),(600,30)],2)
    bank(114,'9a659a',[(0,40),(80,22),(115,15),(149,8),(166,9),(187,3),(226,0),
                        (305,0),(322,4),(329,4),(343,1),(368,0)],
         [(411,0),(436,3),(454,9),(491,15),(508,18),(540,19),(564,38),(600,45)],8)
    for y, tone in [(111,'ffb290'),(114,'fd9b90'),(119,'ed8796'),(125,'d87597'),
                    (132,'b36695'),(141,'995c96'),(149,'784e8f')]:
        rect(0,y,600,156-y,tone)
    base = ['93568e','ee819b','fdac97','9e5891','794581','f89899','c36896']
    for i in range(410):
        x, y = rand.randrange(30,575), rand.randrange(112,156)
        rect(x,y,rand.randint(2,20),1,rand.choice(base[:3] if y<125 else base[3:]))
    for y in range(111,156):
        w = int(12+(y-111)*0.42)
        for _ in range(rand.randint(2,6)):
            rect(423+rand.randrange(-w,w),y,rand.randint(1,10),1,
                 rand.choice(['fffac2','ffdb90','ffcf84'] if y<126 else ['ffbc85','ffdc95','fc9789']))

    # Headlands, windows and lighthouse.
    for side, line in enumerate([[(0,55),(53,34),(96,24),(108,22),(120,17),(132,15),
                                  (151,7),(179,5),(190,2),(218,0)],
                                 [(421,0),(440,5),(448,11),(454,12),(470,12),(485,20),
                                  (511,21),(526,37),(543,41),(567,38),(600,54)]]):
        bank(120,"503569",line,[],123+side)
    for x in list(range(63,147,4))+list(range(479,543,3)):
        h = rand.randrange(6,20)
        pine(x,113-int(abs((133 if x<160 else 478)-x)*0.26),h,"503569")
    tower = [
        "000000010000000","000000010000000","000000111000000","000001111100000",
        "000111111111000","001111111111100","000122222221000","000123212321000",
        "000123212321000","000122222221000","011111111111110","010010010010010",
        "011111111111110","000011111110000","000012222110000","000012221110000",
        "000012221110000","000012221110000","000112221111000","000111111111000",
        "000111111111000","000111111111000","000111111111000","000122222111000",
        "000122222111000","000122212111000","000122212111000","000122222111000",
        "001222222111100","001222222111100","001222222111100","001222222111100",
        "001222222111100","011111111111110","011111111111110"]
    parts.append(sprite(tower,['392854','ffd0a3','fffac2'],456,75))
    rect(470,102,10,6,'392854')
    for i in range(4):
        rect(469+i,102-i,12-2*i,1,'392854')
    rect(472,104,2,2,'ffd388')
    rect(477,104,1,2,'ffd388')
    for i in range(53):
        rect(rand.randint(443,491),rand.randint(120,132),rand.randint(2,13),1,rand.choice(['7f4c83','93528b']))
    for line in [[(0,84),(65,55),(86,44),(94,34),(107,29),(120,27),(128,20),
                  (154,14),(163,8),(189,4),(216,0)],[(456,0),(474,5),(489,13),
                  (502,19),(514,19),(529,30),(542,32),(561,44),(600,58)]]:
        bank(156,'30254f',line,[],44)
    for x in range(61,141,4):
        pine(x,143-max(0,119-x)//2,rand.randrange(9,26),'30254f')
    for x in range(496,560,5):
        pine(x,144-(x-496)//3,rand.randrange(8,24),'30254f')

    rows = re.findall(r'"([0123]+)"', source.read_text(encoding='utf-8'))
    assert list(map(len, rows)) == [40]*64+[8]*32
    for x,y,z,wing in [(315,49,1,0),(327,43,1,1),(406,41,1,0),(434,36,1,1),(477,61,1,1)]:
        parts.append(sprite(rows[64+16*wing:80+16*wing], ['fff0cc','ffc186','594064'],x,y,z))
    # The four strips use two object palettes in Cloudrise.
    for start,end,shades in [(0,32,['fff5c0','ff4058','322044']),(32,64,['fff3b5','ff965b','322044'])]:
        parts.append(sprite(rows[start:end],shades,342,16+start*1.5,1.5))
    return svg(600,156,parts,"The Cloudrise balloon over the coast at sunrise")


def build(repo: Path, out: Path):
    out.mkdir(exist_ok=True,parents=True)
    (out / "coast.svg").write_text(coast(repo / "examples/cloudrise/balloon.asm"), encoding="utf-8", newline="\n")
    (out / "title.svg").write_text(title(), encoding="utf-8", newline="\n")
