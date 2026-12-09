"""Buat ikon aplikasi (kuningan di atas arang): assets\\ikon.png, ikon_32.png, ikon_20.png, ikon.ico.

Jalankan sekali:  python tools\\buat_ikon.py   (butuh Pillow; hanya untuk membuat gambar, tidak ikut di exe)
"""
import os

from PIL import Image, ImageDraw

AKAR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASET = os.path.join(AKAR, "assets")
ARANG, ARANG2 = (22, 20, 18, 255), (38, 34, 30, 255)
KUNINGAN, KUNINGAN_TUA, KUNINGAN_MUDA = (201, 162, 74, 255), (150, 118, 50, 255), (226, 192, 112, 255)


def gambar(n=1024):
    im = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    s = n / 256
    d.rounded_rectangle((8 * s, 8 * s, 248 * s, 248 * s), radius=52 * s, fill=ARANG)
    d.rounded_rectangle((8 * s, 8 * s, 248 * s, 248 * s), radius=52 * s, outline=ARANG2, width=int(4 * s))
    # map / folder: tab belakang + badan
    d.rounded_rectangle((44 * s, 70 * s, 116 * s, 100 * s), radius=10 * s, fill=KUNINGAN_TUA)
    d.rounded_rectangle((44 * s, 84 * s, 212 * s, 190 * s), radius=14 * s, fill=KUNINGAN)
    d.rectangle((44 * s, 104 * s, 212 * s, 108 * s), fill=KUNINGAN_MUDA)
    # kaca pembesar arang di depan map
    cx, cy, r = 150 * s, 146 * s, 34 * s
    d.ellipse((cx - r - 9 * s, cy - r - 9 * s, cx + r + 9 * s, cy + r + 9 * s), fill=ARANG)
    d.ellipse((cx - r, cy - r, cx + r, cy + r), outline=KUNINGAN_MUDA, width=int(10 * s))
    d.line((cx + 25 * s, cy + 25 * s, cx + 54 * s, cy + 54 * s), fill=ARANG, width=int(30 * s))
    d.line((cx + 27 * s, cy + 27 * s, cx + 52 * s, cy + 52 * s), fill=KUNINGAN_MUDA, width=int(14 * s))
    return im


def main():
    os.makedirs(ASET, exist_ok=True)
    besar = gambar()
    besar.resize((256, 256), Image.LANCZOS).save(os.path.join(ASET, "ikon.png"))
    for uk in (32, 20):
        besar.resize((uk, uk), Image.LANCZOS).save(os.path.join(ASET, f"ikon_{uk}.png"))
    besar.resize((256, 256), Image.LANCZOS).save(
        os.path.join(ASET, "ikon.ico"), sizes=[(16, 16), (20, 20), (24, 24), (32, 32), (48, 48), (64, 64),
                                               (128, 128), (256, 256)])
    print("Ikon dibuat di", ASET)


if __name__ == "__main__":
    main()
