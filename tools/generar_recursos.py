# -*- coding: utf-8 -*-
"""Genera assets/, data/ e icon.png del mod Cortinas.

Uso (desde la carpeta del mod):  python tools/generar_recursos.py
Necesita Python 3.9+ y Pillow. Todo lo que sale de aqui es propio: ninguna textura
ni sonido se copia de Minecraft.

Orientacion de los modelos: se dibujan para facing=north. Quien mira esta al norte
(z = 0) y la pared o la ventana queda detras, en z = 16. Su izquierda es x = 16.
"""
import itertools
import json
import random
import shutil
from pathlib import Path

from PIL import Image

ID = "cortinas"
ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets" / ID
DATA = ROOT / "data" / ID

# Color de la tela de cada tinte (propio, no es la paleta del juego).
COLORS = {
    "white": (232, 230, 222),
    "orange": (222, 120, 38),
    "magenta": (184, 70, 170),
    "light_blue": (106, 174, 218),
    "yellow": (238, 194, 60),
    "lime": (126, 188, 46),
    "pink": (234, 146, 170),
    "gray": (78, 84, 90),
    "light_gray": (160, 160, 152),
    "cyan": (34, 140, 146),
    "purple": (122, 52, 166),
    "blue": (56, 66, 156),
    "brown": (118, 78, 48),
    "green": (86, 110, 36),
    "red": (166, 40, 38),
    "black": (36, 36, 42),
}
WOOD = (116, 78, 46)
ROPE = (206, 166, 84)
# Las dos telas de cada color: la de las cortinas y la de los visillos, que es fina y deja pasar la luz.
KINDS = ["", "sheer_"]

FACINGS = ["north", "south", "east", "west"]
TURN = {"north": 0, "east": 90, "south": 180, "west": 270}
HANGS = ["wall", "center"]
ROWS = ["single", "top", "middle", "bottom"]
SIDES = ["single", "left", "middle", "right"]
FLAGS = ["false", "true"]
# La cortina centrada va en medio del bloque: la misma forma, 6 pixeles mas cerca.
SHIFT = {"wall": 0.0, "center": -6.0}


# --------------------------------------------------------------------------- utilidades

def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes((json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))


def tone(color, factor):
    return tuple(max(0, min(255, int(round(c * factor)))) for c in color)


def number(value):
    """Un entero se escribe sin decimales."""
    value = round(value, 5)
    return int(value) if value == int(value) else value


def named(color, kind):
    """Como se llaman un bloque y su objeto."""
    return "%s_%scurtain" % (color, kind)


# --------------------------------------------------------------------------- texturas

# Pliegues de la tela: dos columnas hundidas y dos salientes, igual que el modelo.
FOLD = [0.77, 0.84, 1.0, 0.95]


def gathered_tone(u):
    """Tela recogida: pliegues de un pixel, simetricos desde los dos bordes."""
    edge = min(u, 15 - u)
    return 1.0 if edge % 2 == 1 else 0.72


def cloth_texture(name, color, fold, hem):
    rng = random.Random("%s/%s" % (name, "gathered" if fold is gathered_tone else "cloth"))
    streak = [rng.uniform(-0.02, 0.02) for _ in range(16)]
    image = Image.new("RGB", (16, 16))
    for v in range(16):
        for u in range(16):
            factor = fold(u) + streak[u] + rng.uniform(-0.022, 0.022)
            if hem and v == 12:
                factor *= 1.10 if u % 2 else 1.02
            elif hem and v >= 13:
                factor *= 0.80
            image.putpixel((u, v), tone(color, factor))
    return image


# Los pliegues de la tela fina, que se marcan menos, y lo que clarea la luz que la atraviesa.
SHEER_FOLD = [0.86, 0.90, 1.0, 0.97]
SHEER_LIGHT = 1.05


def sheer_texture(name, color, gathered, hem):
    """La tela de un visillo, tejida al doble de puntos que la otra. Los huecos son huecos de verdad: lo que es
    transparente a medias, los shaders lo pintan macizo cuando lo dibuja una entidad de bloque."""
    rng = random.Random("%s/%s" % (name, "sheer_gathered" if gathered else "sheer"))
    streak = [rng.uniform(-0.02, 0.02) for _ in range(32)]
    image = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
    for v in range(32):
        for u in range(32):
            thread, weft = u % 2 == 0, v % 2 == 0
            if gathered:
                tone_of = gathered_tone(u // 2)
                deep = tone_of < 1.0
                hole = not (deep or thread or weft)
                factor = 0.5 + 0.5 * tone_of
            else:
                fold = u // 2 % 4
                # Los pliegues hundidos quedan mas tupidos que los que sobresalen.
                hole = not (thread or weft) if fold < 2 else thread != weft
                factor = SHEER_FOLD[fold]
            factor = SHEER_LIGHT * (factor + streak[u] + rng.uniform(-0.02, 0.02))
            if hem and v >= 24:
                hole = False
                factor *= 1.06 if v < 26 else 0.86
            if not hole:
                image.putpixel((u, v), tone(color, factor) + (255,))
    return image


def rod_texture():
    """Filas 0-1 frente, 2-3 arriba, 4-5 abajo, 8-11 remate."""
    rng = random.Random("rod")
    rows = {0: 1.16, 1: 0.92, 2: 1.22, 3: 1.08, 4: 0.72, 5: 0.66, 8: 1.0, 9: 1.1, 10: 0.86, 11: 0.7}
    image = Image.new("RGB", (16, 16))
    for v in range(16):
        for u in range(16):
            image.putpixel((u, v), tone(WOOD, rows.get(v, 0.9) + rng.uniform(-0.05, 0.05)))
    return image


def tie_texture():
    """Cordon trenzado que sujeta la cortina abierta."""
    image = Image.new("RGB", (16, 16))
    for v in range(16):
        for u in range(16):
            image.putpixel((u, v), tone(ROPE, [1.08, 0.94, 0.78][(u + v) % 3]))
    return image


def rod_icon():
    """El icono de una barra sin nada colgado, y como ponerle un punto."""
    image = Image.new("RGBA", (16, 16), (0, 0, 0, 0))

    def put(x, y, rgb):
        image.putpixel((x, y), rgb + (255,))

    for x in range(16):
        put(x, 1, tone(WOOD, 1.2))
        put(x, 2, tone(WOOD, 0.82))
    for x in (0, 15):
        put(x, 0, tone(WOOD, 0.95))
        put(x, 3, tone(WOOD, 0.6))
    return image, put


def sheer_item_texture(color):
    """Icono plano de un visillo: un solo pano corrido, con sus huecos."""
    image, put = rod_icon()
    for y in range(3, 15):
        for x in range(2, 14):
            fold = (x - 2) % 4
            if y == 14:
                factor = 0.86
            elif fold < 2 or (x + y) % 2:
                factor = SHEER_FOLD[fold] * (0.92 if y == 3 else 1.0)
            else:
                continue
            put(x, y, tone(color, SHEER_LIGHT * factor))
    for x in range(2, 14, 4):
        put(x, 2, tone(color, 1.0))
        put(x + 1, 2, tone(color, 1.0))
    return image


def item_texture(color):
    """Icono plano: barra y dos panos recogidos a los lados."""
    image, put = rod_icon()
    # Ultima columna del pano izquierdo en cada fila; el derecho es su espejo.
    widths = {3: 7, 4: 7, 5: 7, 6: 6, 7: 6, 8: 5, 9: 4, 10: 3, 11: 4, 12: 4, 13: 5, 14: 5}
    folds = {1: 0.80, 2: 1.0, 3: 0.86, 4: 1.04, 5: 0.84, 6: 1.0, 7: 0.80}
    for y, last in widths.items():
        for x in range(1, last + 1):
            factor = folds[x]
            if x == last and last < 7:
                factor = 0.70
            if y == 3:
                factor *= 0.90
            if y == 14:
                factor *= 0.78
            rgb = tone(ROPE, [1.08, 0.9, 0.76][x % 3]) if y == 10 else tone(color, factor)
            put(x, y, rgb)
            put(15 - x, y, rgb)
    for x in (2, 4, 6):
        put(x, 2, tone(color, 1.0))
        put(15 - x, 2, tone(color, 1.0))
    return image


def mod_icon():
    """Una ventana con dos cortinas rojas recogidas, a 32x32 y ampliada 8 veces."""
    image = Image.new("RGB", (32, 32), (214, 196, 164))
    rng = random.Random("icon")

    def box(x0, y0, x1, y1, rgb):
        for y in range(y0, y1):
            for x in range(x0, x1):
                image.putpixel((x, y), rgb)

    for y in range(32):
        for x in range(32):
            image.putpixel((x, y), tone((214, 196, 164), 1 + rng.uniform(-0.025, 0.025)))
    box(6, 7, 26, 27, tone(WOOD, 0.95))
    for y in range(8, 26):
        box(7, y, 25, y + 1, (134 + (y - 8) * 4, 190 + (y - 8) * 2, 232))
    box(17, 10, 21, 14, (252, 226, 122))
    box(7, 21, 25, 26, (112, 160, 74))
    box(7, 21, 25, 22, (138, 186, 90))
    box(15, 8, 17, 26, tone(WOOD, 1.1))
    box(7, 16, 25, 18, tone(WOOD, 1.1))
    red = COLORS["red"]
    last = {5: 13, 6: 13, 7: 13, 8: 13, 9: 12, 10: 12, 11: 12, 12: 11, 13: 11, 14: 10, 15: 9, 16: 8,
            17: 7, 18: 6, 19: 6, 20: 7, 21: 8, 22: 8, 23: 8, 24: 9, 25: 9, 26: 9, 27: 9, 28: 9}
    for y, edge in last.items():
        for x in range(2, edge + 1):
            factor = [0.82, 1.06, 1.0, 0.76][(x - 2) % 4]
            if x == edge:
                factor = 0.62
            if y >= 27:
                factor *= 0.78
            rgb = tone(ROPE, [1.1, 0.95, 0.8][(x + y) % 3]) if y in (18, 19) else tone(red, factor)
            image.putpixel((x, y), rgb)
            image.putpixel((31 - x, y), rgb)
    box(1, 3, 31, 4, tone(WOOD, 1.3))
    box(1, 4, 31, 5, tone(WOOD, 0.9))
    for x0 in (0, 30):
        box(x0, 2, x0 + 2, 6, tone(WOOD, 0.7))
    return image.resize((256, 256), Image.NEAREST)


# --------------------------------------------------------------------------- modelos

def face_uv(direction, x0, y0, z0, x1, y1, z1):
    """El recorte de textura que Minecraft usa por defecto, escrito a mano para no depender de ello."""
    return {
        "north": [16 - x1, 16 - y1, 16 - x0, 16 - y0],
        "south": [x0, 16 - y1, x1, 16 - y0],
        "west": [z0, 16 - y1, z1, 16 - y0],
        "east": [16 - z1, 16 - y1, 16 - z0, 16 - y0],
        "up": [x0, z0, x1, z1],
        "down": [x0, 16 - z1, x1, 16 - z0],
    }[direction]


def element(box, faces, texture, uv=None, behind=(), ahead=()):
    """Una caja con las caras pedidas. `uv` sustituye el recorte de alguna cara.

    Con la cortina cerrada, la luz del bloque es la de delante si cuelga de una pared, y ninguna si
    cuelga en medio de un hueco. Las caras de `behind` y de `ahead` llevan el `cullface` de atras o
    de delante para tomar la luz que hay a ese lado."""
    x0, y0, z0, x1, y1, z1 = box
    border = {"west": x0 == 0, "east": x1 == 16, "down": y0 == 0, "up": y1 == 16, "north": z0 == 0, "south": z1 == 16}
    out = {}
    for direction in faces:
        rect = (uv or {}).get(direction) or face_uv(direction, *box)
        face = {"uv": [number(max(0, min(16, v))) for v in rect], "texture": texture}
        if direction in behind:
            face["cullface"] = "south"
        elif direction in ahead:
            face["cullface"] = "north"
        elif border[direction]:
            # Una cara en el borde del bloque se ahorra si el vecino la tapa.
            face["cullface"] = direction
        out[direction] = face
    return {"from": [number(v) for v in (x0, y0, z0)], "to": [number(v) for v in (x1, y1, z1)], "faces": out}


def model(elements, textures=None):
    out = {"ambientocclusion": False}
    if textures:
        out["textures"] = textures
    out["elements"] = elements
    return out


def heights(row):
    """Donde empieza y acaba la tela: bajo la barra arriba, un pixel sobre el suelo abajo."""
    bottom = 1 if row in ("single", "bottom") else 0
    top = 13 if row in ("single", "top") else 16
    return bottom, top


def ends(row):
    """Caras de arriba y abajo que quedan a la vista."""
    faces = []
    if row in ("single", "top"):
        faces.append("up")
    if row in ("single", "bottom"):
        faces.append("down")
    return faces


# La columna mas oscura de la tela, para los cantos de un pixel y lo que queda en sombra.
SHADE = [0, 0, 1, 16]
# Las caras que llevan la luz de delante en una cortina colgada en medio de un hueco. Las de arriba y
# abajo asoman por los dos lados y llevan la del bloque.
FRONT = ["north", "west", "east"]


def strips(row, dz, count, ahead=(), lit=False):
    """Tela ondulada: tiras de dos pixeles que se turnan delante y detras. Con `lit`, hay luz dentro del bloque y
    todas las caras toman esa."""
    y0, y1 = heights(row)
    out = []
    for i in range(count):
        x0 = i * 2
        front = i % 2 == 0
        z0 = (13 if front else 14) + dz
        edge = [0, 16 - y1, 1, 16 - y0]
        behind = ["south"] if front else ["south", "west", "east"]
        out.append(element((x0, y0, z0, x0 + 2, y1, z0 + 1),
                           ["north", "south", "west", "east"] + ends(row), "#cloth",
                           {"west": edge, "east": edge}, () if lit else behind, ahead))
        if row in ("single", "top") and front:
            out.append(tab(x0, x0 + 2, dz, ahead, lit))
    return out


def lining(row, hang):
    """El forro. Es lo que tapa la luz: llega a los bordes del bloque, tambien por encima de la barra
    y por debajo del bajo."""
    if hang == "wall":
        return [element((0, 0, 15, 16, 16, 16), ["north", "south", "west", "east"] + ends(row), "#cloth",
                        {"north": SHADE, "west": SHADE, "east": SHADE})]
    # Una hoja en medio de la tela y, bajo el bajo, un pixel macizo: por una hoja se colaria el sol.
    out = [element((0, 0, 8.5, 16, 16, 8.5), ["north", "south"], "#cloth", {"north": SHADE}, ["south"], FRONT)]
    if row in ("single", "bottom"):
        out.append(element((0, 0, 8, 16, 1, 9), ["north", "south", "west", "east", "up", "down"], "#cloth",
                           {"north": SHADE, "west": SHADE, "east": SHADE}, ["south", "up"], FRONT))
    # Si se pone un bloque macizo pegado a la cortina, el juego quita las caras que miran hacia el.
    # Estas dos hojas, escondidas entre las demas, se quedan y tapan el agujero.
    out.append(element((0, 0, 9.1, 16, 16, 9.1), ["north"], "#cloth"))
    out.append(element((0, 0, 7.9, 16, 16, 7.9), ["south"], "#cloth"))
    return out


def tab(x0, x1, dz, ahead=(), lit=False):
    """Presilla que abraza la barra."""
    return element((x0, 13, 12.5 + dz, x1, 15.5, 15.5 + dz),
                   ["north", "south", "west", "east", "up", "down"], "#cloth",
                   {"up": [16 - x1, 0, 16 - x0, 3], "down": [16 - x1, 0, 16 - x0, 3],
                    "west": [0, 0, 3, 2.5], "east": [0, 0, 3, 2.5]}, () if lit else ["south"], ahead and ["north"])


def bundle(row, dz, left, width):
    """Tela recogida contra un borde."""
    y0, y1 = heights(row)
    x0, x1 = (16 - width, 16) if left else (0, width)
    side = ["west", "east"]
    out = [element((x0, y0, 13 + dz, x1, y1, 15 + dz), ["north", "south"] + side + ends(row), "#cloth")]
    for k in range(1, width, 2):
        p0 = 16 - k - 1 if left else k
        out.append(element((p0, y0, 12 + dz, p0 + 1, y1, 13 + dz), ["north"] + side + ends(row), "#cloth",
                           {"west": [0, 16 - y1, 1, 16 - y0], "east": [0, 16 - y1, 1, 16 - y0]}))
    if row in ("single", "top"):
        out.append(tab(x0, x1, dz))
    return out


def tied(row, dz, left, width):
    """Tela recogida y, en la fila de abajo, sujeta con su cordon."""
    out = bundle(row, dz, left, width)
    if row in ("single", "bottom"):
        x0, x1 = (15.5 - width, 16) if left else (0, width + 0.5)
        out.append(element((x0, 8, 11.5 + dz, x1, 10, 15.5 + dz),
                           ["north", "south", "west", "east", "up", "down"], "#tie"))
    return out


# Lo que ocupa la tela recogida: menos si comparte la pieza con la del otro lado.
NARROW, WIDE = 3, 5


def gathered(row, dz, where):
    if where == "both":
        return tied(row, dz, True, NARROW) + tied(row, dz, False, NARROW)
    return tied(row, dz, where == "left", WIDE)


def rod(dz, ahead):
    faces = ["north", "south", "up", "down"]
    front = {"north": [0, 0, 16, 2], "south": [0, 0, 16, 2], "up": [0, 2, 16, 4], "down": [0, 4, 16, 6]}
    out = [element((0, 13, 13 + dz, 16, 15, 15 + dz), faces, "#rod", front, ["south"], ahead)]
    if ahead:
        # La que queda a la vista si un bloque pegado le quita caras a la otra, como en `lining`.
        out.append(element((0, 13.5, 13.5 + dz, 16, 14.5, 14.5 + dz), faces, "#rod", front))
    return out


def rod_end(dz, left, wall):
    """Remate que asoma por el extremo y, contra una pared, su soporte."""
    x0, x1 = (16, 17.5) if left else (-1.5, 0)
    knob = {d: [0, 8, 3, 11] for d in ("north", "south", "west", "east", "up", "down")}
    out = [element((x0, 12.5, 12.5 + dz, x1, 15.5, 15.5 + dz),
                   ["north", "south", "west", "east", "up", "down"], "#rod", knob)]
    if wall:
        b0 = 14.5 if left else 0.5
        out.append(element((b0, 13.5, 15, b0 + 1, 14.5, 16), ["west", "east", "up", "down"], "#rod",
                           {d: [0, 4, 1, 5] for d in ("west", "east", "up", "down")}))
    return out


def write_models():
    blocks = ASSETS / "models" / "block"
    rod_textures = {"particle": ID + ":block/curtain_rod", "rod": ID + ":block/curtain_rod"}
    for hang in HANGS:
        dz = SHIFT[hang]
        ahead = FRONT if hang == "center" else []
        write_json(blocks / ("rod_%s.json" % hang), model(rod(dz, ahead), rod_textures))
        for left in (True, False):
            name = "rod_end_%s_%s" % ("left" if left else "right", hang)
            write_json(blocks / (name + ".json"), model(rod_end(dz, left, hang == "wall"), rod_textures))
        for row in ROWS:
            write_json(blocks / "template" / ("cloth_%s_%s.json" % (row, hang)),
                       model(strips(row, dz, 8, ahead) + lining(row, hang)))
            # Un visillo no lleva forro, y a traves de el entra la luz en su bloque.
            write_json(blocks / "template" / ("sheer_%s_%s.json" % (row, hang)),
                       model(strips(row, dz, 8, lit=hang == "center")))
            for where in ("left", "right", "both"):
                write_json(blocks / "template" / ("gathered_%s_%s_%s.json" % (where, row, hang)),
                           model(gathered(row, dz, where)))
    for color, kind in itertools.product(COLORS, KINDS):
        name, own = named(color, kind), blocks / (kind + color)

        def cloth(folds, row):
            hem = "_hem" if row in ("single", "bottom") else ""
            return "%s:block/%s%s%s" % (ID, name, folds, hem)

        for hang in HANGS:
            for row in ROWS:
                plain = cloth("", row)
                write_json(own / ("cloth_%s_%s.json" % (row, hang)), {
                    "parent": "%s:block/template/%s_%s_%s" % (ID, "sheer" if kind else "cloth", row, hang),
                    "textures": {"particle": plain, "cloth": plain}})
                for where in ("left", "right", "both"):
                    folded = cloth("_gathered", row)
                    write_json(own / ("gathered_%s_%s_%s.json" % (where, row, hang)), {
                        "parent": "%s:block/template/gathered_%s_%s_%s" % (ID, where, row, hang),
                        "textures": {"particle": folded, "cloth": folded, "tie": ID + ":block/curtain_tie"}})
        crumbs = {"particle": cloth("", "single")}
        write_json(own / "crumbs_wall.json", {"textures": crumbs, "elements": []})
        write_json(own / "crumbs_center.json", model([], crumbs))
        write_json(ASSETS / "models" / "item" / (name + ".json"), {
            "parent": "minecraft:item/generated",
            "textures": {"layer0": "%s:item/%s" % (ID, name)}})
        write_json(ASSETS / "items" / (name + ".json"), {
            "model": {"type": "minecraft:model", "model": "%s:item/%s" % (ID, name)}})


def write_blockstates():
    for color, kind in itertools.product(COLORS, KINDS):
        own = kind + color
        # Nada que ver: de aqui salen los trozos de tela que saltan al romperla. Es la primera, y el juego
        # alumbra las demas como ella: si cuelga en medio de un hueco, sin oclusion, para que cada cara lleve
        # la luz de su lado y no la del bloque, que esta a oscuras.
        parts = [{"when": {"hang": hang}, "apply": {"model": "%s:block/%s/crumbs_%s" % (ID, own, hang)}}
                 for hang in HANGS]

        def part(when, name, facing):
            apply = {"model": "%s:block/%s" % (ID, name)}
            if TURN[facing]:
                apply["y"] = TURN[facing]
            parts.append({"when": when, "apply": apply})

        for facing in FACINGS:
            for hang in HANGS:
                at = {"facing": facing, "hang": hang}
                top = dict(at, row="single|top")
                part(top, "rod_" + hang, facing)
                part(dict(top, side="single|left"), "rod_end_left_" + hang, facing)
                part(dict(top, side="single|right"), "rod_end_right_" + hang, facing)
                # Con la tela suelta, el bloque solo tiene la barra: el resto lo dibuja `src/draw.rs`.
                still = dict(at, moving="false")
                for row in ROWS:
                    part(dict(still, open="false", row=row), "%s/cloth_%s_%s" % (own, row, hang), facing)
                    for side, where in (("single", "both"), ("left", "left"), ("right", "right")):
                        part(dict(still, open="true", row=row, side=side),
                             "%s/gathered_%s_%s_%s" % (own, where, row, hang), facing)
        write_json(ASSETS / "blockstates" / (named(color, kind) + ".json"), {"multipart": parts})


def write_textures():
    blocks = ASSETS / "textures" / "block"
    items = ASSETS / "textures" / "item"
    blocks.mkdir(parents=True, exist_ok=True)
    items.mkdir(parents=True, exist_ok=True)
    rod_texture().save(blocks / "curtain_rod.png", optimize=True)
    tie_texture().save(blocks / "curtain_tie.png", optimize=True)
    for color, rgb in COLORS.items():
        for kind, fold in (("", lambda u: FOLD[u % 4]), ("_gathered", gathered_tone)):
            for hem in (False, True):
                end = "%s%s.png" % (kind, "_hem" if hem else "")
                cloth_texture(color, rgb, fold, hem).save(blocks / (color + "_curtain" + end), optimize=True)
                sheer = sheer_texture(color, rgb, fold is gathered_tone, hem)
                sheer.save(blocks / (color + "_sheer_curtain" + end), optimize=True)
        item_texture(rgb).save(items / (color + "_curtain.png"), optimize=True)
        sheer_item_texture(rgb).save(items / (color + "_sheer_curtain.png"), optimize=True)
    mod_icon().save(ROOT / "icon.png", optimize=True)


# --------------------------------------------------------------------------- bloque

def turned(box, facing):
    """Gira una caja dibujada para north, en sentido horario visto desde arriba."""
    x0, y0, z0, x1, y1, z1 = box
    for _ in range(TURN[facing] // 90):
        x0, z0, x1, z1 = 16 - z1, x0, 16 - z0, x1
    return [number(v / 16) for v in (x0, y0, z0, x1, y1, z1)]


def outline(hang, opened, row, side):
    """Lo que se puede senalar: la tela cerrada entera; abierta, solo la barra y lo recogido."""
    dz = SHIFT[hang]
    if not opened:
        return [(0, 0, 12.5 + dz, 16, 16, 16 if hang == "wall" else 15.5 + dz)]
    low = 1 if row in ("single", "bottom") else 0
    boxes = []
    if row in ("single", "top"):
        boxes.append((0, 12.5, 12.5 + dz, 16, 16, 15.5 + dz))
    width = NARROW if side == "single" else WIDE
    if side in ("single", "left"):
        boxes.append((16 - width, low, 12 + dz, 16, 16, 15.5 + dz))
    if side in ("single", "right"):
        boxes.append((0, low, 12 + dz, width, 16, 15.5 + dz))
    return boxes


def shape(hang, opened, row, side):
    """La forma con la que el juego reparte la luz. Tapa la que llega por una cara del bloque si la
    cubre entera: cerrada, la de atras. En medio de un hueco tambien la de delante, porque no se sabe
    cual de los dos lados es la calle. Abierta, la deja pasar."""
    if opened:
        return outline(hang, True, row, side)
    if hang == "wall":
        return [(0, 0, 12.5, 16, 16, 16)]
    return [(0, 0, 0, 16, 16, 1), (0, 0, 15, 16, 16, 16)]


def sheer_shape(hang, opened, row, side):
    """La de un visillo: como no cubre entera ninguna cara, la luz pasa por su bloque como por el aire."""
    if opened:
        return outline(hang, True, row, side)
    return [(0, 0, 12.5 + SHIFT[hang], 16, 16, 15.5 + SHIFT[hang])]


def shape_table(properties, boxes):
    """Una tabla de formas: las cajas de cada combinacion de `properties`, giradas hacia su lado."""
    values = {"facing": FACINGS, "hang": HANGS, "open": FLAGS, "row": ROWS, "side": SIDES}
    table = {}
    for facing, *others in itertools.product(*(values[name] for name in properties)):
        arguments = [value == "true" if value in FLAGS else value for value in others]
        table[",".join([facing] + others)] = [turned(box, facing) for box in boxes(*arguments)]
    return {"properties": properties, "values": table}


def write_blocks():
    properties = ["facing", "hang", "open", "row", "side"]
    shapes = {"": shape_table(properties, shape), "sheer_": shape_table(properties, sheer_shape)}
    outlines = shape_table(properties, outline)
    for color, kind in itertools.product(COLORS, KINDS):
        block = {
            "template": "minecraft:%s_wool" % color,
            "properties": {
                "hardness": 0.2,
                "redstone_conductor": False,
                "push_reaction": "POPPED",
            },
            "state_properties": {
                "facing": {"type": "enum", "values": FACINGS},
                "hang": {"type": "enum", "values": HANGS},
                "open": {"type": "boolean"},
                "moving": {"type": "boolean"},
                "powered": {"type": "boolean"},
                "row": {"type": "enum", "values": ROWS},
                "side": {"type": "enum", "values": SIDES},
            },
            "default_state": {"facing": "north", "hang": "wall", "open": "false", "moving": "false",
                              "powered": "false", "row": "single", "side": "single"},
            "shapes": shapes[kind],
            "outline_context_shapes": {"player": outlines},
            "collision_shapes": {"default": []},
        }
        path = DATA / "horizon" / "block" / (named(color, kind) + ".json")
        path.parent.mkdir(parents=True, exist_ok=True)
        # Las tablas de formas son largas: van sin sangrar.
        path.write_bytes((json.dumps(block, separators=(",", ":")) + "\n").encode("utf-8"))


# --------------------------------------------------------------------------- datos

def unlock(recipe, item_name, items):
    return {
        "parent": "minecraft:recipes/root",
        "criteria": {
            "has_the_recipe": {"conditions": {"recipes": recipe}, "trigger": "minecraft:recipe_unlocked"},
            item_name: {"conditions": {"items": [{"items": items}]}, "trigger": "minecraft:inventory_changed"},
        },
        "requirements": [["has_the_recipe", item_name]],
        "rewards": {"recipes": [recipe]},
    }


def write_data():
    names = {kind: ["%s:%s" % (ID, named(color, kind)) for color in COLORS] for kind in KINDS}
    unlocks = DATA / "advancement" / "recipes" / "decorations"
    for color, kind in itertools.product(COLORS, KINDS):
        path, others = named(color, kind), "#%s:%scurtains" % (ID, kind)
        name = "%s:%s" % (ID, path)
        # Cada cortina sale de la lana de su color. Los visillos salen blancos, de hilo, y se tinen.
        fabric, has = ("minecraft:string", "has_string") if kind else ("minecraft:%s_wool" % color, "has_wool")
        # Se lleva puesto el dibujo que tenga.
        design = {"type": "minecraft:copy_components", "source": "block_entity",
                  "include": ["minecraft:banner_patterns", "minecraft:base_color"]}
        write_json(DATA / "loot_table" / "blocks" / (path + ".json"), {
            "type": "minecraft:block",
            "pools": [{"condition": {"type": "minecraft:survives_explosion"},
                       "entries": [{"type": "minecraft:item", "modifier": design, "name": name}], "rolls": 1}],
            "random_sequence": "%s:blocks/%s" % (ID, path)})
        if not kind or color == "white":
            write_json(DATA / "recipe" / (path + ".json"), {
                "type": "minecraft:crafting_shaped", "category": "building", "group": kind + "curtain",
                "key": {"|": "minecraft:stick", "#": fabric},
                "pattern": ["|||", "###"], "result": {"count": 6, "id": name}})
            write_json(unlocks / (path + ".json"), unlock(name, has, fabric))
        write_json(DATA / "recipe" / ("dye_%s.json" % path), {
            "type": "minecraft:crafting_shaped", "category": "building", "group": "dyed_%scurtain" % kind,
            "key": {"#": others, "D": "minecraft:%s_dye" % color},
            "pattern": ["###", "#D#", "###"], "result": {"count": 8, "id": name}})
        # Como los escudos: la cortina lisa y un estandarte, que aquí sí se gasta.
        write_json(DATA / "recipe" / ("decorate_%s.json" % path), {
            "type": "minecraft:crafting_special_shielddecoration", "banner": "#minecraft:banners",
            "target": name, "result": {"id": name}})
        write_json(unlocks / ("dye_%s.json" % path),
                   unlock("%s:dye_%s" % (ID, path), "has_%scurtain" % kind, others))
    for registry, kind in itertools.product(("block", "item"), KINDS):
        write_json(DATA / "tags" / registry / (kind + "curtains.json"), {"values": names[kind]})
    # Las tijeras las quitan tan deprisa como la lana.
    write_json(ROOT / "data" / "minecraft" / "tags" / "block" / "shears_major_breaking_speed.json",
               {"values": ["#%s:%scurtains" % (ID, kind) for kind in KINDS]})
    write_json(DATA / "horizon" / "creative_tab" / "cortinas.json", {
        "title": "itemGroup.%s.cortinas" % ID, "icon": "%s:red_curtain" % ID,
        "items": names[""] + names["sheer_"]})


# --------------------------------------------------------------------------- textos y sonidos

ENGLISH = ["White", "Orange", "Magenta", "Light Blue", "Yellow", "Lime", "Pink", "Gray", "Light Gray", "Cyan",
           "Purple", "Blue", "Brown", "Green", "Red", "Black"]
SPANISH = ["blanca", "naranja", "magenta", "azul claro", "amarilla", "verde lima", "rosa", "gris", "gris claro",
           "cian", "morada", "azul", "marrón", "verde", "roja", "negra"]
# Los visillos son masculinos.
SPANISH_SHEER = ["blanco", "naranja", "magenta", "azul claro", "amarillo", "verde lima", "rosa", "gris",
                 "gris claro", "cian", "morado", "azul", "marrón", "verde", "rojo", "negro"]
# Cada variante nombra los colores como los nombra el juego en ese idioma.
VARIANTS = {
    "es_es": {},
    "es_mx": {"brown": "café"},
    "es_ar": {"light_blue": "celeste", "purple": "violeta"},
    "es_cl": {"light_blue": "celeste", "pink": "rosada", "brown": "café"},
    "es_ec": {"magenta": "fucsia", "light_blue": "celeste", "pink": "rosada", "cyan": "turquesa", "brown": "café"},
    "es_uy": {"light_blue": "celeste", "purple": "violeta"},
    "es_ve": {"light_blue": "azul cielo", "lime": "verde limón", "cyan": "turquesa"},
}
PORTUGUESE = ["Branca", "Laranja", "Magenta", "Azul-Clara", "Amarela", "Verde-Limão", "Rosa", "Cinza", "Cinza-Clara",
              "Ciano", "Roxa", "Azul", "Marrom", "Verde", "Vermelha", "Preta"]
FRENCH = ["blanc", "orange", "magenta", "bleu clair", "jaune", "vert clair", "rose", "gris", "gris clair", "cyan",
          "violet", "bleu", "marron", "vert", "rouge", "noir"]
GERMAN = ["Weißer", "Oranger", "Magenta", "Hellblauer", "Gelber", "Hellgrüner", "Rosa", "Grauer", "Hellgrauer",
          "Türkiser", "Violetter", "Blauer", "Brauner", "Grüner", "Roter", "Schwarzer"]
GERMAN_SHEER = ["Weiße", "Orange", "Magenta", "Hellblaue", "Gelbe", "Hellgrüne", "Rosa", "Graue", "Hellgraue",
                "Türkise", "Violette", "Blaue", "Braune", "Grüne", "Rote", "Schwarze"]
# El visillo de un color en cada idioma, y los colores.
SHEER = {
    "pt_br": ("Cortina de Voil %s", PORTUGUESE),
    "pt_pt": ("Cortina de Voile %s", PORTUGUESE),
    "fr_fr": ("Voilage %s", FRENCH),
    "fr_ca": ("Voilage %s", FRENCH),
    "de_de": ("%s Gardine", GERMAN_SHEER),
}
# Las cortinas, la de un color, los colores con lo que cambia en cada variante, y lo que se oye.
OTHERS = {
    "pt_br": ("Cortinas", "Cortina %s", PORTUGUESE, {}, "Cortina se abre", "Cortina se fecha"),
    "pt_pt": ("Cortinas", "Cortina %s", PORTUGUESE,
              {"lime": "Verde-Lima", "gray": "Cinzenta", "light_gray": "Cinzento-Clara", "cyan": "Cíano",
               "brown": "Castanha"}, "Cortina aberta", "Cortina fechada"),
    "fr_fr": ("Rideaux", "Rideau %s", FRENCH, {}, "Rideau qui s'ouvre", "Rideau qui se ferme"),
    "fr_ca": ("Rideaux", "Rideau %s", FRENCH,
              {"light_blue": "bleu pâle", "lime": "vert lime", "light_gray": "gris pâle", "purple": "mauve",
               "brown": "brun"}, "Rideau qui s'ouvre", "Rideau qui se ferme"),
    "de_de": ("Vorhänge", "%s Vorhang", GERMAN, {}, "Vorhang öffnet sich", "Vorhang schließt sich"),
}


# Los textos del ajuste en cada idioma, en el orden de OPTIONS de src/quality.rs.
SETTING = {
    "en": ("Curtain movement",
           "How much curtains move with the wind and with whatever walks through them. Automatic follows your "
           "video settings and eases off if curtains slow the game down. Minimal only moves them when they open "
           "or close.",
           ("Automatic", "Full", "Reduced", "Minimal")),
    "es": ("Movimiento de las cortinas",
           "Cuánto se mueven las cortinas con el viento y con quien las cruza. En automático depende de tus "
           "opciones gráficas, y se reduce si las cortinas hacen que el juego vaya lento. En mínimo solo se "
           "mueven al abrirse y al cerrarse.",
           ("Automático", "Completo", "Reducido", "Mínimo")),
    "pt": ("Movimento das cortinas",
           "O quanto as cortinas se movem com o vento e com quem passa por elas. No automático, depende dos gráficos "
           "escolhidos e diminui se as cortinas deixarem o jogo lento. No mínimo, só se movem ao abrir e ao fechar.",
           ("Automático", "Completo", "Reduzido", "Mínimo")),
    "fr": ("Mouvement des rideaux",
           "À quel point les rideaux bougent avec le vent et au passage de ceux qui les traversent. En mode "
           "automatique, cela dépend des graphismes choisis et diminue si les rideaux ralentissent le jeu. En mode "
           "minimal, ils ne bougent que lorsqu'ils s'ouvrent ou se ferment.",
           ("Automatique", "Complet", "Réduit", "Minimal")),
    "de": ("Bewegung der Vorhänge",
           "Wie stark sich Vorhänge im Wind bewegen und wenn jemand hindurchgeht. Automatisch richtet sich nach den "
           "Grafikeinstellungen und verringert die Bewegung, wenn Vorhänge das Spiel verlangsamen. Bei Minimal "
           "bewegen sie sich nur beim Öffnen und Schließen.",
           ("Automatisch", "Voll", "Verringert", "Minimal")),
}


def write_texts():
    def lang(code, title, block, sheer, opens, closes):
        texts = {"itemGroup.%s.cortinas" % ID: title}
        for kind, called in zip(KINDS, (block, sheer)):
            texts.update(("block.%s.%s" % (ID, named(color, kind)), called(color, i)) for i, color in enumerate(COLORS))
        texts["subtitles.%s.curtain.open" % ID] = opens
        texts["subtitles.%s.curtain.close" % ID] = closes
        label, tooltip, options = SETTING[code[:2]]
        setting = "%s.options.movement" % ID
        texts.update({setting: label, setting + ".tooltip": tooltip})
        texts.update(("%s.%s" % (setting, key), option)
                     for key, option in zip(("auto", "full", "reduced", "minimal"), options))
        write_json(ASSETS / "lang" / (code + ".json"), texts)

    def colored(block, colors, changes):
        return lambda color, i: block % changes.get(color, colors[i])

    lang("en_us", "Curtains", colored("%s Curtain", ENGLISH, {}), colored("%s Sheer Curtain", ENGLISH, {}),
         "Curtain opens", "Curtain closes")
    for code, changes in VARIANTS.items():
        sheer = {color: word.replace("rosada", "rosado") for color, word in changes.items()}
        lang(code, "Cortinas", colored("Cortina %s", SPANISH, changes), colored("Visillo %s", SPANISH_SHEER, sheer),
             "Se abre una cortina", "Se cierra una cortina")
    for code, (title, block, colors, changes, opens, closes) in OTHERS.items():
        lang(code, title, colored(block, colors, changes), colored(*SHEER[code], changes), opens, closes)
    # El roce de tela del juego, nombrado (no copiado) y con subtitulo propio.
    rustle = "minecraft:item.armor.equip_leather"
    write_json(ASSETS / "sounds.json", {
        "block.curtain.open": {"subtitle": "subtitles.%s.curtain.open" % ID,
                               "sounds": [{"name": rustle, "type": "event"}]},
        "block.curtain.close": {"subtitle": "subtitles.%s.curtain.close" % ID,
                                "sounds": [{"name": rustle, "type": "event"}]}})


def main():
    for folder in (ROOT / "assets", ROOT / "data"):
        if folder.exists():
            shutil.rmtree(folder)
    write_textures()
    write_models()
    write_blockstates()
    write_blocks()
    write_data()
    write_texts()
    files = [p for folder in ("assets", "data") for p in (ROOT / folder).rglob("*") if p.is_file()]
    print("%d archivos, %d KiB" % (len(files), sum(p.stat().st_size for p in files) // 1024))


if __name__ == "__main__":
    main()
