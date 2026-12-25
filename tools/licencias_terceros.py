"""Escribe LICENCIAS_TERCEROS.md y LICENCIAS/ (textos de cada dependencia Rust). Uso: python licencias_terceros.py <destino>"""
import json, os, shutil, subprocess, sys

raiz = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
destino = sys.argv[1]
m = json.loads(subprocess.run(["cargo", "metadata", "--features", "vst3", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"], cwd=raiz, capture_output=True, check=True).stdout.decode("utf-8"))
usados = {n["id"] for n in m["resolve"]["nodes"]}
textos = os.path.join(destino, "LICENCIAS")
os.makedirs(textos, exist_ok=True)
filas = []
for p in sorted(m["packages"], key=lambda p: p["name"]):
    if p["id"] not in usados or p["name"] == "nordicoe":
        continue
    carpeta = os.path.dirname(p["manifest_path"])
    # en los repos con varios crates (nih-plug) la licencia está en la raíz
    for d in (carpeta, os.path.dirname(carpeta)):
        archivos = [f for f in os.listdir(d) if f.upper().startswith(("LICENSE", "LICENCE", "COPYING", "UNLICENSE", "NOTICE")) and os.path.isfile(os.path.join(d, f))]
        if archivos:
            for f in archivos:
                shutil.copyfile(os.path.join(d, f), os.path.join(textos, f"{p['name']}-{p['version']}-{f}"))
            break
    filas.append(f"| {p['name']} {p['version']} | {p.get('license') or 'ver LICENCIAS/'} | {', '.join(a.split(' <')[0] for a in p['authors'][:3])} |")
with open(os.path.join(destino, "LICENCIAS_TERCEROS.md"), "w", encoding="utf-8") as f:
    f.write("# Dependencias de terceros\n\n| Crate | Licencia | Autores |\n|---|---|---|\n" + "\n".join(filas) + "\n")
print(len(filas), "dependencias")
