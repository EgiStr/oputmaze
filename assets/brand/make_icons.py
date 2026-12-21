"""Build oputmaze icon assets from source.png (needs Pillow). Run: python assets/brand/make_icons.py"""
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFont

HERE = Path(__file__).parent
ORANGE, DARK, LIGHT = (255, 128, 72), (13, 14, 18), (244, 245, 247)
S = 1024


def tile(radius=0.225):
    """Exact square rounded tile, drawn 4x and downsampled for clean edges."""
    big = Image.new("RGBA", (S * 4, S * 4))
    ImageDraw.Draw(big).rounded_rectangle((0, 0, S * 4 - 1, S * 4 - 1), radius * S * 4, fill=DARK)
    return big.resize((S, S), Image.LANCZOS)


def master():
    """The generated mark, snapped to the exact brand colours and centred on the exact tile."""
    src = Image.open(HERE / "source.png").convert("RGB").crop((227, 219, 1027, 996))
    r, _, b = src.split()
    alpha = r.point(lambda v: max(0, min(255, round((v - 20) * 255 / 215))))
    # pixel is the off-white play triangle when blue is high
    white = b.point(lambda v: 255 if v > 165 else 0)
    color = Image.composite(Image.new("RGB", src.size, LIGHT), Image.new("RGB", src.size, ORANGE), white)
    mark = color.convert("RGBA")
    mark.putalpha(alpha)
    w = round(S * 0.74)
    mark = mark.resize((w, round(w * src.height / src.width)), Image.LANCZOS)
    out = tile()
    out.alpha_composite(mark, ((S - mark.width) // 2, (S - mark.height) // 2))
    return out


def small():
    """Simplified mark for 16-20 px: one octagon ring and the play triangle."""
    big = tile(0.2).resize((S * 4, S * 4), Image.LANCZOS)
    d = ImageDraw.Draw(big)

    def octagon(inset, cut, fill):
        a, z, c = inset * 4 * S, (1 - inset) * 4 * S, cut * 4 * S
        d.polygon([(a + c, a), (z - c, a), (z, a + c), (z, z - c), (z - c, z), (a + c, z), (a, z - c), (a, a + c)], fill=fill)

    octagon(0.08, 0.25, ORANGE)
    octagon(0.21, 0.18, DARK)
    d.polygon([(v[0] * 4 * S, v[1] * 4 * S) for v in ((0.37, 0.31), (0.37, 0.69), (0.71, 0.50))], fill=LIGHT)
    return big.resize((S, S), Image.LANCZOS)


def lockup(mark):
    """Mark + wordmark on the dark brand background."""
    font = ImageFont.truetype(str(HERE.parent / "fonts" / "Inter-SemiBold.ttf"), 210)
    left, top, right, bottom = font.getbbox("oputmaze")
    m, pad, gap = 320, 80, 64
    out = Image.new("RGBA", (pad * 2 + m + gap + right - left, pad * 2 + m), DARK)
    out.alpha_composite(mark.resize((m, m), Image.LANCZOS), (pad, pad))
    d = ImageDraw.Draw(out)
    xtop, xbot = font.getbbox("ou")[1], font.getbbox("ou")[3]  # centre on the x-height
    d.text((pad + m + gap - left, out.height / 2 - (xtop + xbot) / 2), "oputmaze", font=font, fill=LIGHT)
    return out


def main():
    full, tiny = master(), small()
    full.save(HERE / "oputmaze-1024.png")
    sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
    frames = [(tiny if s <= 20 else full).resize((s, s), Image.LANCZOS) for s in sizes]
    for s, f in zip(sizes, frames):
        if s in (32, 256):
            f.save(HERE / f"oputmaze-{s}.png")
    frames[-1].save(HERE / "oputmaze.ico", sizes=[(s, s) for s in sizes], append_images=frames[:-1])
    lockup(full).save(HERE / "oputmaze-lockup.png")


if __name__ == "__main__":
    main()
