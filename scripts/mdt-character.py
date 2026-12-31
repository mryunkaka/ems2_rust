"""Select the operator's character on the visible MDT chooser after manual login."""
import csv
import io
import os
import re
import subprocess
import time
from collections import defaultdict
from pathlib import Path

from PIL import ImageGrab

HEADINGS = {"select character", "select your character", "choose character",
            "choose your character", "pilih karakter", "pilih karakter anda"}
HOST = re.compile(r"(?:https://)?mdt\.imeroleplay\.com(?:/[^\s]*)?", re.I)


def command(*args):
    return subprocess.check_output(args, text=True, timeout=8, stderr=subprocess.DEVNULL).strip()


def window():
    wid = command("xdotool", "getactivewindow")
    if not re.fullmatch(r"iMe MDT [—-] Mozilla Firefox", command("xdotool", "getwindowname", wid), re.I):
        return None
    pid = command("xdotool", "getwindowpid", wid)
    if Path(f"/proc/{pid}/exe").resolve().name != "firefox":
        return None
    geo = dict(line.split("=", 1) for line in command("xdotool", "getwindowgeometry", "--shell", wid).splitlines())
    return wid, *(int(geo[k]) for k in ("X", "Y", "WIDTH", "HEIGHT"))


def lines(image):
    buf = io.BytesIO()
    image.save(buf, "PNG")
    data = subprocess.run(["tesseract", "stdin", "stdout", "--psm", "11", "tsv"],
                          input=buf.getvalue(), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                          timeout=10, check=True, env=dict(os.environ, OMP_THREAD_LIMIT="1"))
    groups = defaultdict(list)
    for row in csv.DictReader(io.StringIO(data.stdout.decode()), delimiter="\t", quoting=csv.QUOTE_NONE):
        if row["level"] == "5" and row["text"].strip():
            groups[row["block_num"], row["par_num"], row["line_num"]].append(row)
    for words in groups.values():
        first, last = words[0], words[-1]
        yield (" ".join(w["text"] for w in words).casefold(),
               (int(first["left"]) + int(last["left"]) + int(last["width"])) // 2,
               int(first["top"]) + int(first["height"]) // 2,
               min(float(w["conf"]) for w in words))


def choose(rows, character):
    headings = [y for text, _, y, score in rows if text.strip(" :") in HEADINGS and score >= 75]
    matches = [(x, y, score) for text, x, y, score in rows if text == character.casefold()]
    if len(headings) != 1 or len(matches) != 1:
        return None
    if any(re.search(r"cloudflare|captcha|steam|verify you are human|sign in|log in", t) for t, *_ in rows):
        return None
    x, y, score = matches[0]
    if score >= 85 and y > headings[0]:
        return x, y


def detect(character, report=None):
    geom = window()
    if not geom:
        return None
    _, x, y, width, height = geom
    image = ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).crop((x, y, x+width, y+height))
    # Read the Firefox address bar separately from the web content.
    toolbar = image.crop((0, 36, width, 84)).convert("L")
    urls = [t for t, _, _, score in lines(toolbar.resize((width*2, 96))) if HOST.fullmatch(t) and score >= 65]
    if len(urls) != 1 or re.search(r"/(?:profile/|profile-search|auth/)", urls[0]):
        return None
    rows = list(lines(image.crop((0, 90, width, height))))
    if any("verify you are human" in t or "login with steam" in t for t, *_ in rows):
        if report:
            report()
        return None
    if "/login" in urls[0]:
        return None
    point = choose(rows, character)
    if point:
        return geom, x + point[0], y + 90 + point[1]


def main():
    character = os.environ["EMS_MDT_CHARACTER"].strip()
    if not character:
        raise ValueError("Missing character")
    next_notice = 0

    def login_required():
        nonlocal next_notice
        if time.monotonic() >= next_notice:
            print("MDT keluar. Menunggu verifikasi manual dan login Steam.", flush=True)
            next_notice = time.monotonic() + 900

    while True:
        try:
            first = detect(character, login_required)
            if not first:
                continue
            time.sleep(1)
            if detect(character) != first or window() != first[0]:
                continue
            _, x, y = first
            command("xdotool", "mousemove", str(x), str(y), "click", "1")
            print("Pilihan karakter MDT diklik.", flush=True)
            time.sleep(120)
        except (OSError, subprocess.SubprocessError, ValueError, KeyError):
            continue
        finally:
            time.sleep(5)


if __name__ == "__main__":
    main()
