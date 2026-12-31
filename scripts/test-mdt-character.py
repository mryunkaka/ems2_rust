import runpy
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

mdt = runpy.run_path(str(Path(__file__).with_name("mdt-character.py")))
name = "Michael Moore"
img = Image.new("RGB", (900, 400), "#202226")
draw = ImageDraw.Draw(img)
font = ImageFont.truetype("DejaVuSans.ttf", 26)
draw.text((80, 40), "Select Character", font=font)
draw.text((80, 140), name, font=font)
rows = list(mdt["lines"](img))
choose = mdt["choose"]
assert choose(rows, name)
assert not choose(rows, "Michael")
assert not choose(rows + rows[-1:], name)
assert not choose(rows[1:], name)
for prompt in ("steam", "cloudflare", "captcha", "sign in"):
    assert not choose(rows + [(prompt, 0, 0, 98)], name)
assert not mdt["HOST"].fullmatch("mdt.imeroleplay.com.example.org")
assert mdt["HOST"].fullmatch("mdt.imeroleplay.com/characters")
print("10 checks passed")
