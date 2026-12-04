"""Extract the icon artwork and avatar used by the harness from its Penpot export."""

import argparse
import html
import json
import subprocess
import zipfile
from pathlib import Path

BOARD = "daf69730-8ceb-8024-8009-039939cc1836"
VARIANTS = {"sun", "unlock", "volume-x", "eye-off"}


def svg_shape(shape):
    kind = shape["type"]
    if kind not in ("rect", "circle", "path"):
        return ""
    fill = next(iter(shape.get("fills") or []), {})
    stroke = next(iter(shape.get("strokes") or []), {})
    if not (fill or stroke):
        return ""
    paint = (
        f'fill="{fill.get("fillColor", "none")}" fill-opacity="{fill.get("fillOpacity", 1)}" '
        f'stroke="{stroke.get("strokeColor", "none")}" stroke-opacity="{stroke.get("strokeOpacity", 1)}" '
        f'stroke-width="{stroke.get("strokeWidth", 0)}" stroke-linejoin="round" stroke-linecap="round"'
    )
    if kind == "path":
        return f'<path d="{html.escape(shape["content"], quote=True)}" {paint}/>'
    x, y, w, h = (shape["selrect"][k] for k in ("x", "y", "width", "height"))
    if kind == "circle":
        return f'<ellipse cx="{x + w / 2}" cy="{y + h / 2}" rx="{w / 2}" ry="{h / 2}" {paint}/>'
    radius = shape.get("r1") or 0
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" {paint}/>'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    args.destination.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.archive) as archive:
        names = archive.namelist()
        shapes = {
            o["id"]: o
            for n in names
            if "/pages/" in n and n.count("/") == 4 and n.endswith(".json")
            for o in [json.loads(archive.read(n))]
        }
        avatar = next(o for o in shapes.values() if o["name"] == "bg")
        media = avatar["fills"][0]["fillImage"]["id"]
        media = json.loads(
            archive.read(next(n for n in names if n.endswith(f"/media/{media}.json")))
        )
        subprocess.run(
            [
                "magick",
                "jpeg:-",
                "-auto-orient",
                "-resize",
                "150x150^",
                "-gravity",
                "center",
                "-extent",
                "150x150",
                "(",
                "+clone",
                "-alpha",
                "transparent",
                "-background",
                "none",
                "-fill",
                "white",
                "-draw",
                "circle 74.5,74.5 74.5,0",
                ")",
                "-compose",
                "CopyOpacity",
                "-composite",
                "-strip",
                str(args.destination / "avatar.png"),
            ],
            input=archive.read(f"objects/{media['mediaId']}.jpg"),
            check=True,
        )

        def render_children(shape):
            return svg_shape(shape) + "".join(
                render_children(shapes[k])
                for k in shape.get("shapes", [])
                if not shapes[k].get("hidden")
            )

        def render_icon(shape, name):
            x, y, w, h = (shape["selrect"][k] for k in ("x", "y", "width", "height"))
            body = render_children(shape)
            svg = (
                f'<svg xmlns="http://www.w3.org/2000/svg" width="{round(w * 3)}" height="{round(h * 3)}" '
                f'viewBox="{x} {y} {w} {h}">{body}</svg>'
            )
            subprocess.run(
                [
                    "magick",
                    "-background",
                    "none",
                    "svg:-",
                    "-strip",
                    str(args.destination / f"{name}.png"),
                ],
                input=svg.encode(),
                check=True,
            )

        done = set()
        for key in shapes[BOARD]["shapes"]:
            shape = shapes[key]
            name = shape["name"]
            if shape["type"] not in ("frame", "group") or name in done:
                continue
            done.add(name)
            if name in VARIANTS:
                for key in shape["shapes"]:
                    variant = shapes[key]
                    render_icon(
                        variant, name + ("-alt" if variant.get("hidden") else "")
                    )
            else:
                render_icon(shape, name)


if __name__ == "__main__":
    main()
