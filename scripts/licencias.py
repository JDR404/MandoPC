"""Genera LICENCIAS-DE-TERCEROS.txt con las licencias de lo que se distribuye.

Uso: python scripts/licencias.py   (desde la raiz del proyecto, tras cambiar dependencias)
"""
import collections
import json
import pathlib
import subprocess

ANDROID = "Jetpack Compose, AndroidX (Activity, Lifecycle y dependencias), Kotlin, kotlinx.coroutines, OkHttp y Okio"


def run(*args):
    return subprocess.run(args, capture_output=True, text=True, encoding="utf-8", check=True).stdout


tree = run("cargo", "tree", "-p", "mandopc", "--target", "x86_64-pc-windows-msvc", "-e", "normal",
           "--prefix", "none", "--format", "{p}")
used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
packages = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked"))["packages"]

texts = collections.OrderedDict()
apache = None
for package in sorted(packages, key=lambda p: (p["name"], p["version"])):
    if (package["name"], "v" + package["version"]) not in used or package["name"].startswith("mandopc"):
        continue
    label = f"{package['name']} {package['version']} ({package['license'] or 'ver texto'})"
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(f for f in folder.rglob("*") if f.is_file() and len(f.relative_to(folder).parts) <= 2
                   and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"))
                   and f.suffix.lower() in ("", ".txt", ".md", ".apache", ".mit", "-mit", "-apache"))
    if not files:
        texts.setdefault("(El paquete no incluye el texto; se aplica la licencia indicada.)", []).append(label)
    for file in files:
        text = file.read_text("utf-8", errors="replace").replace("\r\n", "\n").strip()
        if apache is None and "Apache License" in text and "Version 2.0" in text and len(text) > 9000:
            apache = text
        owners = texts.setdefault(text, [])
        if label not in owners:
            owners.append(label)

out = ["LICENCIAS DE TERCEROS DE MANDOPC", "",
       "El programa de PC usa Slint bajo su licencia libre de regalias 2.0 (https://slint.dev).", "",
       "La app Android usa componentes con licencia Apache 2.0: " + ANDROID + ".",
       "El texto de la licencia Apache 2.0 esta al final.", ""]
for text, owners in texts.items():
    out += ["=" * 90, *owners, "-" * 90, text, ""]
out += ["=" * 90, "Apache License 2.0 (componentes de la app Android)", "-" * 90, apache or ""]
pathlib.Path("LICENCIAS-DE-TERCEROS.txt").write_text("\n".join(out) + "\n", "utf-8", newline="\n")
print(len(used), "paquetes,", len(texts), "textos distintos, Apache incluido:", bool(apache))
