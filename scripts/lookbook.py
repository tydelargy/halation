#!/usr/bin/env python3
"""Fetch test photos, run them through the stocks, and update the README lookbook.

    cargo build --release
    python3 scripts/lookbook.py                 # the photos in lookbook.json
    python3 scripts/lookbook.py --input DIR     # your own photos (png, jpg, tif, exr, raw)

Full-size downloads and renders stay under target/, which git ignores. Only small
JPEG sheets and their credits are written to docs/lookbook/. Needs Pillow.
"""

import argparse
import html
import json
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

from PIL import Image, ImageDraw, ImageOps

ROOT = Path(__file__).resolve().parent.parent
CACHE = ROOT / "target" / "lookbook"
OUT = ROOT / "docs" / "lookbook"
README = ROOT / "README.md"
START, END = "<!-- lookbook:start -->", "<!-- lookbook:end -->"
AGENT = "halation-lookbook/0.1 (https://github.com/tydelargy/halation)"
API = "https://commons.wikimedia.org/w/api.php?"
EXTENSIONS = {".png", ".jpg", ".jpeg", ".tif", ".tiff", ".exr", ".dng", ".cr2", ".cr3",
              ".nef", ".arw", ".raf", ".rw2", ".orf"}


def get(url, attempts=4):
    """Fetch a URL, waiting and trying again when the server says it is busy."""
    request = urllib.request.Request(url, headers={"User-Agent": AGENT})
    for attempt in range(attempts):
        try:
            with urllib.request.urlopen(request, timeout=120) as response:
                return response.read()
        except urllib.error.HTTPError as error:
            if error.code not in (429, 503) or attempt == attempts - 1:
                raise
            after = error.headers.get("Retry-After", "")
            wait = int(after) if after.isdigit() else 5 * 2 ** attempt
            print(f"server busy ({error.code}), trying again in {wait} s", file=sys.stderr)
            time.sleep(min(wait, 60))


def plain(markup):
    return html.unescape(re.sub(r"<[^>]+>", "", markup)).strip()


def fetch(title):
    """Download one Wikimedia Commons file once. Returns (path, credit)."""
    name = re.sub(r"[^A-Za-z0-9.]+", "-", title)
    path, note = CACHE / "src" / name, CACHE / "src" / (name + ".json")
    if not (path.exists() and note.exists()):
        query = urllib.parse.urlencode({
            "action": "query", "format": "json", "titles": "File:" + title,
            "prop": "imageinfo", "iiprop": "url|extmetadata",
        })
        page = next(iter(json.loads(get(API + query))["query"]["pages"].values()))
        if "imageinfo" not in page:
            raise RuntimeError("not found on Wikimedia Commons")
        info = page["imageinfo"][0]
        meta = info["extmetadata"]
        credit = {
            "title": title,
            "author": plain(meta.get("Artist", {}).get("value", "unknown")),
            "licence": plain(meta.get("LicenseShortName", {}).get("value", "unknown")),
            "page": info["descriptionurl"],
        }
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(get(info["url"]))
        note.write_text(json.dumps(credit))
        time.sleep(2)  # Commons limits how fast one client may ask.
    return path, json.loads(note.read_text())


def fetch_unsplash(entry):
    """Download one Unsplash photo once. Returns (path, credit).

    A copy saved by hand at the same path is used as it is.
    """
    path = CACHE / "src" / f"unsplash-{entry['unsplash']}.jpg"
    if not path.exists():
        data = get(f"https://unsplash.com/photos/{entry['unsplash']}/download?force=true")
        # A bot check answers with a web page, which must not be kept as a photo.
        if not data.startswith(b"\xff\xd8"):
            raise RuntimeError("the server did not send a JPEG")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    credit = {"title": entry["title"], "author": entry["author"],
              "licence": "Unsplash License", "page": entry["page"]}
    return path, credit


def render(binary, source, variant, edge):
    out = CACHE / "render" / source.stem / (variant["label"].replace(" ", "-") + ".png")
    out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [str(binary), "film", str(source), "-o", str(out),
         "--max-edge", str(edge), *variant["args"]],
        check=True,
    )
    return out


def open_rgb(path):
    image = Image.open(path)
    # 16-bit PNGs and EXIF rotation are both handled here.
    return ImageOps.exif_transpose(image).convert("RGB")


def sheet(renders, width=480, columns=3):
    """A grid with one cell per variant: the whole frame above a 1:1 crop."""
    cells = []
    for label, path in renders:
        image = open_rgb(path)
        thumb = image.resize((width, round(image.height * width / image.width)),
                             Image.Resampling.LANCZOS)
        # A crop at 100%, so softness and grain are visible. It sits higher in
        # upright frames, which is where a portrait's face usually is.
        cw, ch = min(width, image.width), min(width // 2, image.height)
        focus = 1 / 3 if image.height > image.width else 1 / 2
        left = (image.width - cw) // 2
        top = max(0, round(image.height * focus) - ch // 2)
        crop = image.crop((left, top, left + cw, top + ch))
        cell = Image.new("RGB", (width, 24 + thumb.height + 4 + ch), "#111111")
        ImageDraw.Draw(cell).text((6, 6), label, fill="#eeeeee")
        cell.paste(thumb, (0, 24))
        cell.paste(crop, (0, 28 + thumb.height))
        cells.append(cell)
    rows = (len(cells) + columns - 1) // columns
    height = max(c.height for c in cells)
    canvas = Image.new("RGB", (columns * width + (columns - 1) * 8,
                               rows * height + (rows - 1) * 8), "#111111")
    for i, cell in enumerate(cells):
        canvas.paste(cell, ((i % columns) * (width + 8), (i // columns) * (height + 8)))
    return canvas


def update_readme(entries):
    lines = [START, "## Lookbook", "",
             "Made by `scripts/lookbook.py`. Under each frame is a crop at 100%.", ""]
    heading = None
    for group, name, credit in entries:
        if group != heading:
            lines += [f"### {group}", ""]
            heading = group
        lines += [f"![{name}](docs/lookbook/{name}.jpg)", ""]
        if credit:
            # Creative Commons asks for share-alike; the Unsplash licence does not.
            shared = ("" if credit["licence"] == "Unsplash License"
                      else "; this sheet is shared under the same licence")
            lines += [f"Source: [{credit['title']}]({credit['page']}) by {credit['author']}, "
                      f"{credit['licence']}. Resized and processed{shared}.", ""]
    block = "\n".join(lines + [END])
    text = README.read_text(encoding="utf-8")
    if START in text and END in text:
        head, rest = text.split(START, 1)
        text = head + block + rest.split(END, 1)[1]
    else:
        text = text.replace("## Status:", block + "\n\n## Status:", 1)
        if START not in text:
            text += "\n" + block + "\n"
    README.write_text(text, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--input", type=Path, help="use the photos in this folder")
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/halation")
    parser.add_argument("--edge", type=int, default=2400, help="render long edge")
    args = parser.parse_args()
    if not args.binary.exists():
        sys.exit(f"{args.binary} not found: run `cargo build --release` first")
    config = json.loads((ROOT / "scripts/lookbook.json").read_text())

    if args.input:
        # Your own photos go to target/ only: they are never put in the repo.
        out = CACHE / "local"
        sources = [(None, p, None) for p in sorted(args.input.iterdir())
                   if p.suffix.lower() in EXTENSIONS]
    else:
        out, sources, missed = OUT, [], []
        for group, photos in config["photos"].items():
            for photo in photos:
                # A string is a Commons file name; a table is an Unsplash photo.
                try:
                    found = fetch(photo) if isinstance(photo, str) else fetch_unsplash(photo)
                    sources.append((group, *found))
                except Exception as error:
                    missed.append(photo)
                    print(f"could not fetch {photo!r}: {error}", file=sys.stderr)
    if not sources:
        sys.exit("no photos to process")

    out.mkdir(parents=True, exist_ok=True)
    entries = []
    for group, source, credit in sources:
        renders = [(v["label"], render(args.binary, source, v, args.edge))
                   for v in config["variants"]]
        name = re.sub(r"[^a-z0-9]+", "-", source.stem.lower()).strip("-")[:60]
        sheet(renders).save(out / f"{name}.jpg", quality=80, progressive=True)
        entries.append((group, name, credit))
    if not args.input:
        update_readme(entries)
    print(f"wrote {len(entries)} sheet(s) to {out}")
    if not args.input and missed:
        print(f"{len(missed)} photo(s) are missing. Unsplash photos can be downloaded in a "
              f"browser and saved as {CACHE / 'src'}/unsplash-<id>.jpg; then run again.",
              file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
