#!/usr/bin/env python3
"""Package a Trunk `dist/` directory as one self-contained HTML file.

The wasm payload is gzip-compressed, base64-encoded, and decoded in the page
with `DecompressionStream`; the wasm-bindgen JS module is inlined. This avoids
absolute asset URLs and makes the Web release work when opened directly or
served from any path.
"""

from __future__ import annotations

import base64
import gzip
import html as html_lib
import pathlib
import re
import sys


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("usage: package_web_single.py DIST_DIR OUTPUT_HTML")

    dist = pathlib.Path(sys.argv[1])
    output = pathlib.Path(sys.argv[2])
    index_path = dist / "index.html"
    js_files = sorted(dist.glob("*.js"))
    wasm_files = sorted(dist.glob("*_bg.wasm"))
    if not index_path.is_file() or len(js_files) != 1 or len(wasm_files) != 1:
        raise SystemExit(
            f"expected index.html, one JS file, and one *_bg.wasm in {dist}"
        )

    index = index_path.read_text(encoding="utf-8")
    script = js_files[0].read_text(encoding="utf-8").replace("</script>", "<\\/script>")
    wasm_gz = gzip.compress(wasm_files[0].read_bytes(), compresslevel=9, mtime=0)
    wasm_b64 = base64.b64encode(wasm_gz).decode("ascii")

    inline_script = f"""<script type="module">
{script}
try {{
    const __zielBinary = atob("{wasm_b64}");
    const __zielGz = new Uint8Array(__zielBinary.length);
    for (let __zielIndex = 0; __zielIndex < __zielBinary.length; __zielIndex += 1) {{
        __zielGz[__zielIndex] = __zielBinary.charCodeAt(__zielIndex);
    }}
    const __zielStream = new Blob([__zielGz]).stream().pipeThrough(
        new DecompressionStream("gzip")
    );
    const __zielWasm = new Uint8Array(
        await new Response(__zielStream).arrayBuffer()
    );
    await __wbg_init({{ module_or_path: __zielWasm }});
}} catch (__zielError) {{
    const __zielStartup = document.getElementById("startup");
    if (__zielStartup) {{
        __zielStartup.hidden = false;
        __zielStartup.textContent = "Ziel failed to start: " + __zielError;
    }}
    throw __zielError;
}}
</script>"""

    index = re.sub(
        r'<script type="module">.*?</script>',
        lambda _: inline_script,
        index,
        count=1,
        flags=re.DOTALL,
    )
    if "__wbg_init" not in index or "DecompressionStream" not in index:
        raise SystemExit("index.html does not contain the expected Trunk module script")
    index = re.sub(r"<link\b[^>]*(?:modulepreload|preload)[^>]*>", "", index)

    repo = pathlib.Path(__file__).resolve().parent.parent
    license_blocks = []
    for name in ("LICENSE", "THIRD_PARTY_LICENSES.md", "THIRD_PARTY_NOTICES.md"):
        path = repo / name
        if path.is_file():
            license_blocks.append(
                f"<h2>{html_lib.escape(name)}</h2>"
                f"<pre>{html_lib.escape(path.read_text(encoding='utf-8'))}</pre>"
            )
    if license_blocks:
        index = index.replace(
            "</body>",
            "<details style=\"display:none\">"
            "<summary>Licenses</summary>"
            + "".join(license_blocks)
            + "</details></body>",
        )

    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(index, encoding="utf-8")
    print(f"wrote {output} ({output.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
