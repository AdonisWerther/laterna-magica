"""Generate Prism-Rainbow Laterna Magica icons (PNG 256/1024, multi-size ICO, macOS ICNS)
plus a Rolleiflex TLR + Prism comparison concept PNG.

Compatible with Pillow 5.2.0+ (uses rectangle + 4 ellipses instead of rounded_rectangle).
"""
import math
import os
import struct
from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICON_DIR = os.path.join(ROOT, "assets", "icon")
SCRATCH = r"C:\Users\LarsJ\.gemini\antigravity\brain\81a5db36-cfd7-4aae-882d-8849670419b2\scratch"

# Diagonal Analog Spectral Palette (from user reference media_1798721965908_f9835ab3.jpg)
PRISM_COLORS = [
    (232, 28, 79, 255),   # Crimson / Magenta
    (240, 92, 68, 255),   # Coral Red
    (245, 140, 56, 255),  # Analog Orange
    (246, 216, 96, 255),  # Warm Yellow
    (232, 168, 190, 255), # Soft Rose
    (64, 86, 216, 255),   # Cobalt / Indigo
]


def rounded_rect_mask(size, box, radius):
    mask = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(mask)
    x0, y0, x1, y1 = box
    r = radius
    d.rectangle([x0 + r, y0, x1 - r, y1], fill=255)
    d.rectangle([x0, y0 + r, x1, y1 - r], fill=255)
    d.ellipse([x0, y0, x0 + 2 * r, y0 + 2 * r], fill=255)
    d.ellipse([x1 - 2 * r, y0, x1, y0 + 2 * r], fill=255)
    d.ellipse([x0, y1 - 2 * r, x0 + 2 * r, y1], fill=255)
    d.ellipse([x1 - 2 * r, y1 - 2 * r, x1, y1], fill=255)
    return mask


def draw_rounded_box(img, box, radius, fill, outline=None, outline_width=0):
    s = img.size[0]
    m = rounded_rect_mask(s, box, radius)
    if fill[3] > 0:
        layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        fill_img = Image.new("RGBA", (s, s), fill)
        layer.paste(fill_img, (0, 0), m)
        img.alpha_composite(layer) if hasattr(img, "alpha_composite") else img.paste(Image.alpha_composite(img, layer), (0, 0))
    if outline and outline_width > 0:
        inner = (box[0] + outline_width, box[1] + outline_width, box[2] - outline_width, box[3] - outline_width)
        mi = rounded_rect_mask(s, inner, max(1, radius - outline_width))
        ring = Image.new("L", (s, s), 0)
        ring_px = ring.load()
        mp = m.load()
        mip = mi.load()
        for y in range(max(0, int(box[1]) - 2), min(s, int(box[3]) + 2)):
            for x in range(max(0, int(box[0]) - 2), min(s, int(box[2]) + 2)):
                a = mp[x, y] - mip[x, y]
                if a > 0:
                    ring_px[x, y] = a
        ol_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        ol_fill = Image.new("RGBA", (s, s), outline)
        ol_layer.paste(ol_fill, (0, 0), ring)
        img.paste(Image.alpha_composite(img, ol_layer), (0, 0))


def make_base_squircle(s=1024):
    canvas = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bg = Image.new("RGBA", (s, s), (12, 14, 19, 255))
    # Subtle deep radial ambient sheen inside obsidian squircle
    glow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse([int(s * 0.30), int(s * 0.14), int(s * 1.15), int(s * 0.92)], fill=(45, 52, 86, 95))
    gd.ellipse([int(s * 0.08), int(s * 0.45), int(s * 0.72), int(s * 1.05)], fill=(120, 26, 52, 55))
    glow = glow.filter(ImageFilter.GaussianBlur(radius=int(s * 0.11)))
    bg = Image.alpha_composite(bg, glow)

    margin = int(s * 0.055)
    rad = int(s * 0.215)
    mask = rounded_rect_mask(s, (margin, margin, s - margin, s - margin), rad)
    canvas.paste(bg, (0, 0), mask)

    # Crisp glass rim highlight
    draw_rounded_box(
        canvas,
        (margin, margin, s - margin, s - margin),
        rad,
        fill=(0, 0, 0, 0),
        outline=(255, 255, 255, 36),
        outline_width=max(2, int(s * 0.006)),
    )
    return canvas, mask


def render_laterna_prism(s=1024):
    base, sq_mask = make_base_squircle(s)

    # Layer 1: Bold fanned 6-band Prism-Rainbow light beam shooting rightward from lens
    beam = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bd = ImageDraw.Draw(beam)
    lx = int(s * 0.49)
    ly = int(s * 0.54)
    n = len(PRISM_COLORS)
    top_y_end = int(s * 0.15)
    bot_y_end = int(s * 0.92)
    x_end = int(s * 0.98)
    lens_half_h = int(s * 0.068)
    for i, col in enumerate(PRISM_COLORS):
        t0 = i / n
        t1 = (i + 1) / n
        sy0 = int(ly - lens_half_h + t0 * 2 * lens_half_h)
        sy1 = int(ly - lens_half_h + t1 * 2 * lens_half_h)
        ey0 = int(top_y_end + t0 * (bot_y_end - top_y_end))
        ey1 = int(top_y_end + t1 * (bot_y_end - top_y_end))
        # Subtle soft horizontal skew matching reference
        skew = int(s * 0.04)
        poly = [(lx, sy0), (x_end, ey0 - skew), (x_end, ey1 - skew), (lx, sy1)]
        bd.polygon(poly, fill=col)

    # Soft optical bloom behind crisp prism stripes
    bloom = beam.filter(ImageFilter.GaussianBlur(radius=int(s * 0.042)))
    bloom_soft = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bloom_soft.paste(bloom, (0, 0), sq_mask)
    base = Image.alpha_composite(base, Image.blend(Image.new("RGBA", (s, s), (0, 0, 0, 0)), bloom_soft, 0.58))

    # Crisp stripes masked inside squircle
    crisp_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    crisp_layer.paste(beam, (0, 0), sq_mask)
    base = Image.alpha_composite(base, crisp_layer)

    # Layer 2: Sleek dark-metal/silver Laterna Magica lantern silhouette on left
    lamp = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    ld = ImageDraw.Draw(lamp)

    # Chimney cap & neck
    draw_rounded_box(lamp, (int(s * 0.21), int(s * 0.19), int(s * 0.37), int(s * 0.255)), int(s * 0.025), (218, 224, 236, 255))
    ld.rectangle([int(s * 0.235), int(s * 0.245), int(s * 0.345), int(s * 0.37)], fill=(158, 166, 184, 255))
    # Chimney collar
    draw_rounded_box(lamp, (int(s * 0.22), int(s * 0.315), int(s * 0.36), int(s * 0.355)), int(s * 0.015), (235, 240, 248, 255))

    # Main lantern housing (brushed metallic silver-slate with inner recessed plate)
    body_box = (int(s * 0.145), int(s * 0.345), int(s * 0.435), int(s * 0.745))
    draw_rounded_box(lamp, body_box, int(s * 0.055), (34, 38, 48, 255), outline=(228, 233, 242, 255), outline_width=int(s * 0.018))
    # Subtle side handle / hinge detail
    draw_rounded_box(lamp, (int(s * 0.19), int(s * 0.415), int(s * 0.39), int(s * 0.675)), int(s * 0.028), (22, 25, 33, 255), outline=(120, 130, 150, 140), outline_width=int(s * 0.008))
    # Warm filament slit inside lantern housing
    draw_rounded_box(lamp, (int(s * 0.265), int(s * 0.48), int(s * 0.315), int(s * 0.61)), int(s * 0.018), (248, 214, 118, 220))

    # Slide carrier / bellows collar
    draw_rounded_box(lamp, (int(s * 0.415), int(s * 0.42), int(s * 0.468), int(s * 0.66)), int(s * 0.018), (196, 204, 218, 255))

    # Stepped brass/silver lens barrel
    draw_rounded_box(lamp, (int(s * 0.455), int(s * 0.455), int(s * 0.518), int(s * 0.625)), int(s * 0.016), (236, 240, 248, 255))

    # Glowing white-gold aperture glass lens
    lens_glow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    lgd = ImageDraw.Draw(lens_glow)
    lgd.ellipse([int(s * 0.468), int(s * 0.455), int(s * 0.562), int(s * 0.625)], fill=(255, 252, 240, 220))
    lens_glow = lens_glow.filter(ImageFilter.GaussianBlur(radius=int(s * 0.022)))
    lamp = Image.alpha_composite(lamp, lens_glow)
    ld = ImageDraw.Draw(lamp)
    ld.ellipse([int(s * 0.485), int(s * 0.478), int(s * 0.542), int(s * 0.602)], fill=(255, 252, 244, 255), outline=(245, 198, 92, 255), width=max(2, int(s * 0.008)))

    # Base plinth feet
    draw_rounded_box(lamp, (int(s * 0.13), int(s * 0.725), int(s * 0.45), int(s * 0.775)), int(s * 0.022), (218, 224, 236, 255))

    return Image.alpha_composite(base, lamp)


def render_rolleiflex_prism(s=1024):
    base, sq_mask = make_base_squircle(s)

    # Diagonal analog prism bands across the obsidian backdrop (direct homage to reference!)
    stripes = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    sd = ImageDraw.Draw(stripes)
    band_w = int(s * 0.095)
    start_x = int(s * 0.44)
    skew = int(s * 0.34)
    for i, col in enumerate(PRISM_COLORS):
        x0 = start_x + i * band_w
        x1 = x0 + band_w
        poly = [(x0 + skew, -20), (x1 + skew, -20), (x1 - skew, s + 20), (x0 - skew, s + 20)]
        sd.polygon(poly, fill=(col[0], col[1], col[2], 215))
    bloom = stripes.filter(ImageFilter.GaussianBlur(radius=int(s * 0.045)))
    b_masked = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    b_masked.paste(bloom, (0, 0), sq_mask)
    s_masked = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    s_masked.paste(stripes, (0, 0), sq_mask)
    base = Image.alpha_composite(base, Image.blend(Image.new("RGBA", (s, s), (0, 0, 0, 0)), b_masked, 0.50))
    base = Image.alpha_composite(base, s_masked)

    # Iconic Rolleiflex TLR twin-lens silhouette centered
    cam = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    cd = ImageDraw.Draw(cam)
    # Waist-level viewfinder hood
    draw_rounded_box(cam, (int(s * 0.32), int(s * 0.14), int(s * 0.68), int(s * 0.255)), int(s * 0.032), (24, 28, 36, 255), outline=(232, 236, 244, 255), outline_width=int(s * 0.016))
    # Main body
    draw_rounded_box(cam, (int(s * 0.26), int(s * 0.225), int(s * 0.74), int(s * 0.855)), int(s * 0.06), (20, 23, 30, 248), outline=(232, 236, 244, 255), outline_width=int(s * 0.018))
    # Upper viewing lens
    cx = s // 2
    uy, ur = int(s * 0.41), int(s * 0.105)
    cd.ellipse([cx - ur, uy - ur, cx + ur, uy + ur], fill=(16, 20, 30, 255), outline=(235, 238, 246, 255), width=int(s * 0.018))
    cd.ellipse([cx - int(ur * 0.66), uy - int(ur * 0.66), cx + int(ur * 0.66), uy + int(ur * 0.66)], fill=(64, 86, 216, 230))
    cd.ellipse([cx - int(ur * 0.28), uy - int(ur * 0.36), cx + int(ur * 0.08), uy], fill=(255, 255, 255, 190))
    # Lower taking lens
    ty, tr = int(s * 0.665), int(s * 0.128)
    cd.ellipse([cx - tr, ty - tr, cx + tr, ty + tr], fill=(14, 16, 22, 255), outline=(235, 238, 246, 255), width=int(s * 0.02))
    cd.ellipse([cx - int(tr * 0.72), ty - int(tr * 0.72), cx + int(tr * 0.72), ty + int(tr * 0.72)], fill=(232, 28, 79, 235))
    cd.ellipse([cx - int(tr * 0.50), ty - int(tr * 0.50), cx + int(tr * 0.50), ty + int(tr * 0.50)], fill=(246, 216, 96, 245))
    cd.ellipse([cx - int(tr * 0.28), ty - int(tr * 0.28), cx + int(tr * 0.28), ty + int(tr * 0.28)], fill=(12, 14, 19, 255))
    cd.ellipse([cx - int(tr * 0.14), ty - int(tr * 0.20), cx + int(tr * 0.02), ty - int(tr * 0.04)], fill=(255, 255, 255, 210))
    # Winding crank knob on right side
    draw_rounded_box(cam, (int(s * 0.745), int(s * 0.61), int(s * 0.80), int(s * 0.72)), int(s * 0.015), (225, 230, 240, 255))
    # Subtle side badge dot
    cd.ellipse([int(s * 0.305), int(s * 0.275), int(s * 0.345), int(s * 0.315)], fill=(232, 28, 79, 255))
    return Image.alpha_composite(base, cam)


def write_icns(img1024, out_path):
    """Minimal valid macOS .icns writer embedding PNG payloads for standard icon types."""
    import io
    entries = []
    for ostype, px in [(b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024)]:
        resized = img1024.resize((px, px), Image.ANTIALIAS if hasattr(Image, "ANTIALIAS") else Image.LANCZOS)
        buf = io.BytesIO()
        resized.save(buf, format="PNG")
        payload = buf.getvalue()
        entries.append(ostype + struct.pack(">I", 8 + len(payload)) + payload)
    body = b"".join(entries)
    with open(out_path, "wb") as f:
        f.write(b"icns" + struct.pack(">I", 8 + len(body)) + body)


def render_laterna_prism_foreground(s=1024):
    """Transparent-background Prism-Rainbow Laterna Magica artwork for Android Adaptive Icon foreground."""
    beam = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bd = ImageDraw.Draw(beam)
    lx = int(s * 0.49)
    ly = int(s * 0.54)
    n = len(PRISM_COLORS)
    top_y_end = int(s * 0.16)
    bot_y_end = int(s * 0.90)
    x_end = int(s * 0.94)
    lens_half_h = int(s * 0.068)
    for i, col in enumerate(PRISM_COLORS):
        t0 = i / n
        t1 = (i + 1) / n
        sy0 = int(ly - lens_half_h + t0 * 2 * lens_half_h)
        sy1 = int(ly - lens_half_h + t1 * 2 * lens_half_h)
        ey0 = int(top_y_end + t0 * (bot_y_end - top_y_end))
        ey1 = int(top_y_end + t1 * (bot_y_end - top_y_end))
        skew = int(s * 0.04)
        poly = [(lx, sy0), (x_end, ey0 - skew), (x_end, ey1 - skew), (lx, sy1)]
        bd.polygon(poly, fill=col)

    lamp = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    ld = ImageDraw.Draw(lamp)
    draw_rounded_box(lamp, (int(s * 0.21), int(s * 0.19), int(s * 0.37), int(s * 0.255)), int(s * 0.025), (218, 224, 236, 255))
    ld.rectangle([int(s * 0.235), int(s * 0.245), int(s * 0.345), int(s * 0.37)], fill=(158, 166, 184, 255))
    draw_rounded_box(lamp, (int(s * 0.22), int(s * 0.315), int(s * 0.36), int(s * 0.355)), int(s * 0.015), (235, 240, 248, 255))
    body_box = (int(s * 0.145), int(s * 0.345), int(s * 0.435), int(s * 0.745))
    draw_rounded_box(lamp, body_box, int(s * 0.055), (34, 38, 48, 255), outline=(228, 233, 242, 255), outline_width=int(s * 0.018))
    draw_rounded_box(lamp, (int(s * 0.19), int(s * 0.415), int(s * 0.39), int(s * 0.675)), int(s * 0.028), (22, 25, 33, 255), outline=(120, 130, 150, 140), outline_width=int(s * 0.008))
    draw_rounded_box(lamp, (int(s * 0.265), int(s * 0.48), int(s * 0.315), int(s * 0.61)), int(s * 0.018), (248, 214, 118, 220))
    draw_rounded_box(lamp, (int(s * 0.415), int(s * 0.42), int(s * 0.468), int(s * 0.66)), int(s * 0.018), (196, 204, 218, 255))
    draw_rounded_box(lamp, (int(s * 0.455), int(s * 0.455), int(s * 0.518), int(s * 0.625)), int(s * 0.016), (236, 240, 248, 255))
    ld.ellipse([int(s * 0.485), int(s * 0.478), int(s * 0.542), int(s * 0.602)], fill=(255, 252, 244, 255), outline=(245, 198, 92, 255), width=max(2, int(s * 0.008)))
    draw_rounded_box(lamp, (int(s * 0.13), int(s * 0.725), int(s * 0.45), int(s * 0.775)), int(s * 0.022), (218, 224, 236, 255))

    return Image.alpha_composite(beam, lamp)


def generate_android_icons(laterna_sq, resample):
    res_dir = os.path.join(ROOT, "android", "app", "src", "main", "res")
    # 1. Adaptive Icon foreground (432x432 transparent canvas, art strictly inside 66/108 dp safe zone ~264px)
    fg_art = render_laterna_prism_foreground(1024).resize((268, 268), resample)
    fg_canvas = Image.new("RGBA", (432, 432), (0, 0, 0, 0))
    offset = (432 - 268) // 2
    fg_canvas.paste(fg_art, (offset, offset), fg_art)
    fg_dir = os.path.join(res_dir, "drawable-nodpi")
    os.makedirs(fg_dir, exist_ok=True)
    fg_canvas.save(os.path.join(fg_dir, "ic_launcher_foreground.png"))

    # 2. Adaptive Icon background matching obsidian squircle (#0C0E13)
    bg_xml = os.path.join(res_dir, "values", "ic_launcher_background.xml")
    os.makedirs(os.path.dirname(bg_xml), exist_ok=True)
    with open(bg_xml, "w", encoding="utf-8") as f:
        f.write('<?xml version="1.0" encoding="utf-8"?>\n<resources>\n    <color name="ic_launcher_background">#0C0E13</color>\n</resources>\n')

    # 3. Perfectly smooth circular round icon (obsidian circle + soft bloom + crisp foreground art)
    round_mask = Image.new("L", (1024, 1024), 0)
    rd = ImageDraw.Draw(round_mask)
    rd.ellipse([24, 24, 1000, 1000], fill=255)
    round_bg = Image.new("RGBA", (1024, 1024), (12, 14, 19, 255))
    glow = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse([300, 140, 1140, 920], fill=(45, 52, 86, 95))
    gd.ellipse([80, 450, 720, 1050], fill=(120, 26, 52, 55))
    glow = glow.filter(ImageFilter.GaussianBlur(radius=110))
    round_bg = Image.alpha_composite(round_bg, glow)
    laterna_fg = render_laterna_prism_foreground(1024)
    round_fg_small = laterna_fg.resize((780, 780), resample)
    fg_layer = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    fg_layer.paste(round_fg_small, (122, 122), round_fg_small)
    round_comp = Image.alpha_composite(round_bg, fg_layer)
    laterna_round = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    laterna_round.paste(round_comp, (0, 0), round_mask)

    for density, px in [("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)]:
        mdir = os.path.join(res_dir, f"mipmap-{density}")
        os.makedirs(mdir, exist_ok=True)
        laterna_sq.resize((px, px), resample).save(os.path.join(mdir, "ic_launcher.png"))
        laterna_round.resize((px, px), resample).save(os.path.join(mdir, "ic_launcher_round.png"))


def main():
    os.makedirs(ICON_DIR, exist_ok=True)
    os.makedirs(SCRATCH, exist_ok=True)
    laterna = render_laterna_prism(1024)
    rolleiflex = render_rolleiflex_prism(1024)

    laterna.save(os.path.join(SCRATCH, "icon_concept_laterna.png"))
    rolleiflex.save(os.path.join(SCRATCH, "icon_concept_rolleiflex.png"))

    resample = Image.ANTIALIAS if hasattr(Image, "ANTIALIAS") else Image.LANCZOS
    laterna.save(os.path.join(ICON_DIR, "laterna_magica_1024.png"))
    laterna.resize((256, 256), resample).save(os.path.join(ICON_DIR, "laterna_magica_256.png"))
    laterna.save(
        os.path.join(ICON_DIR, "laterna_magica.ico"),
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    write_icns(laterna, os.path.join(ICON_DIR, "laterna_magica.icns"))
    generate_android_icons(laterna, resample)
    print("ICONS_GENERATED_OK")


if __name__ == "__main__":
    main()
