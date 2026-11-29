"""Makes the sample pictures for test_ocr.py (Pillow only).

    python make_samples.py <out dir>

paragraph.png  - a dark-mode paragraph of English text (typical "explain this" picture)
screenshot.png - a screenshot-like window: title bar, sidebar, code and a table of text
photo.png      - a photo-like picture with no text (smooth gradients, blobs, noise)
devanagari.png - a Hindi paragraph (OCRia does not support Devanagari: must fall back)
tiny.png       - a 3-word caption (below the default 4-word threshold)
"""
import os
import random
import sys

from PIL import Image, ImageDraw, ImageFilter, ImageFont

FONTS = r"C:\Windows\Fonts"


def font(name, size):
    for n in (name, "segoeui.ttf", "arial.ttf"):
        try:
            return ImageFont.truetype(os.path.join(FONTS, n), size)
        except OSError:
            continue
    return ImageFont.load_default()


def wrap(d, text, f, width):
    lines, cur = [], ""
    for w in text.split():
        t = (cur + " " + w).strip()
        if d.textlength(t, font=f) <= width:
            cur = t
        else:
            lines.append(cur)
            cur = w
    if cur:
        lines.append(cur)
    return lines


def paragraph(path):
    im = Image.new("RGB", (640, 300), (30, 32, 38))
    d = ImageDraw.Draw(im)
    d.text((20, 16), "Release notes", font=font("segoeuib.ttf", 26), fill=(240, 240, 245))
    body = ("The scheduler now batches idempotent retries and backs off exponentially, "
            "which reduces tail latency under partial outages. Operators should review "
            "the new circuit breaker thresholds before upgrading to this version.")
    y = 64
    f = font("segoeui.ttf", 18)
    for line in wrap(d, body, f, 600):
        d.text((20, y), line, font=f, fill=(210, 212, 220))
        y += 28
    im.save(path)


def screenshot(path):
    im = Image.new("RGB", (900, 560), (245, 245, 247))
    d = ImageDraw.Draw(im)
    d.rectangle((0, 0, 900, 34), fill=(32, 32, 36))
    d.text((12, 7), "settings.py - Visual Studio Code", font=font("segoeui.ttf", 15), fill=(230, 230, 230))
    d.rectangle((0, 34, 190, 560), fill=(236, 237, 241))
    for i, n in enumerate(["Explorer", "Search", "Source Control", "Extensions", "Run and Debug"]):
        d.text((16, 52 + i * 34), n, font=font("segoeui.ttf", 15), fill=(40, 40, 50))
    code = ["import os", "DEBUG = False", "ALLOWED_HOSTS = ['example.com']",
            "DATABASES = {'default': {'ENGINE': 'sqlite3'}}", "TIMEOUT_SECONDS = 30"]
    cf = font("consola.ttf", 16)
    for i, l in enumerate(code):
        d.text((214, 56 + i * 26), l, font=cf, fill=(20, 20, 20))
    d.line((200, 220, 880, 220), fill=(200, 200, 205))
    rows = [("Name", "Status", "Updated"), ("api-gateway", "Healthy", "2 min ago"),
            ("billing-worker", "Degraded", "11 min ago"), ("search-index", "Healthy", "1 hour ago")]
    tf = font("segoeui.ttf", 16)
    for r, row in enumerate(rows):
        for c, cell in enumerate(row):
            d.text((214 + c * 220, 240 + r * 34), cell, font=tf, fill=(30, 30, 40))
    d.rounded_rectangle((214, 420, 360, 458), 8, fill=(0, 103, 192))
    d.text((240, 429), "Save changes", font=tf, fill=(255, 255, 255))
    im.save(path)


def photo(path):
    random.seed(7)
    w, h = 640, 420
    im = Image.new("RGB", (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            px[x, y] = (int(90 + 120 * y / h), int(140 + 60 * x / w), int(200 - 80 * y / h))
    d = ImageDraw.Draw(im)
    d.ellipse((380, 40, 480, 140), fill=(255, 230, 120))  # sun
    d.polygon([(0, 330), (160, 190), (300, 330)], fill=(70, 90, 80))
    d.polygon([(200, 340), (420, 160), (640, 340)], fill=(55, 75, 70))
    d.rectangle((0, 330, w, h), fill=(60, 110, 70))
    for _ in range(40):
        x, y, r = random.randint(0, w), random.randint(330, h), random.randint(4, 14)
        d.ellipse((x, y, x + r, y + r), fill=(40 + random.randint(0, 50), 120, 60))
    im = im.filter(ImageFilter.GaussianBlur(1.4))
    px = im.load()
    for y in range(h):
        for x in range(w):
            n = random.randint(-6, 6)
            r, g, b = px[x, y]
            px[x, y] = (max(0, min(255, r + n)), max(0, min(255, g + n)), max(0, min(255, b + n)))
    im.save(path)


def devanagari(path):
    im = Image.new("RGB", (640, 220), (255, 255, 255))
    d = ImageDraw.Draw(im)
    f = None
    for n in ("Nirmala.ttc", "Nirmala.ttf", "mangal.ttf"):
        try:
            f = ImageFont.truetype(os.path.join(FONTS, n), 26)
            break
        except OSError:
            continue
    f = f or ImageFont.load_default()
    text = "भारत एक विशाल देश है। यहाँ अनेक भाषाएँ बोली जाती हैं और लोग मिलजुल कर रहते हैं।"
    y = 20
    for line in wrap(d, text, f, 600):
        d.text((20, y), line, font=f, fill=(10, 10, 10))
        y += 46
    im.save(path)


def tiny(path):
    im = Image.new("RGB", (300, 80), (255, 255, 255))
    ImageDraw.Draw(im).text((20, 20), "Sunset over water", font=font("segoeui.ttf", 24), fill=(20, 20, 20))
    im.save(path)


if __name__ == "__main__":
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    for name, fn in (("paragraph", paragraph), ("screenshot", screenshot), ("photo", photo),
                     ("devanagari", devanagari), ("tiny", tiny)):
        fn(os.path.join(out, name + ".png"))
    print("samples in", out)
