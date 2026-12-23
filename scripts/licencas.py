#!/usr/bin/env python3
"""Generates LICENCAS-DE-TERCEIROS.txt with the licenses of Enxamecast's dependencies.

    python3 scripts/licencas.py            writes the file
    python3 scripts/licencas.py --check    fails if the file is out of date

Run it whenever Cargo.lock changes. Only dependencies that ship in the installers
are included (Linux, Windows and the WebAssembly interface); those used only for
tests or for the build are left out.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "LICENCAS-DE-TERCEIROS.txt"
TARGETS = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "wasm32-unknown-unknown"]
LICENSE_FILE = re.compile(r"^(licen[sc]e|copying|notice|unlicense|copyright)([-_.].*)?$", re.I)
CODE = {".rs", ".py", ".html", ".json", ".toml", ".c", ".h", ".go", ".js", ".ts"}
LINE = "=" * 78

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""

# webview2-com-sys embeds Microsoft's WebView2 loader but does not ship its
# license. Text taken from the Microsoft.Web.WebView2 package on NuGet.
WEBVIEW2 = """Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * The name of Microsoft Corporation, or the names of its contributors
may not be used to endorse or promote products derived from this
software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""

# Runs as a separate program. The binaries come from scripts/ffmpeg.py, and the GPL text
# and the source addresses go next to them, in the ffmpeg folder.
FFMPEG = ["FFmpeg (instaladores do Windows e AppImage / Windows installers and AppImage) - GPL-3.0",
          "    Licença e código-fonte / License and source: ffmpeg/LICENSE.txt, ffmpeg/SOURCE.txt",
          "    https://github.com/BtbN/FFmpeg-Builds"]

# Interface fonts, embedded in ui/fonts/ with the license text alongside.
# (name, license, address, license file)
FONTS = [
    ("Big Shoulders Display (fonte / font)", "OFL-1.1",
     "https://github.com/xotypeco/big_shoulders", "OFL-BigShouldersDisplay.txt"),
    ("Barlow (fonte / font)", "OFL-1.1",
     "https://github.com/jpt/barlow", "OFL-Barlow.txt"),
]

HEADER = """LICENÇAS DE TERCEIROS / THIRD-PARTY LICENSES

O Enxamecast é distribuído sob a licença MIT (arquivo LICENSE). Ele inclui os
componentes abaixo, cada um sob a sua própria licença.

Enxamecast is distributed under the MIT license (LICENSE file). It includes the
components below, each under its own license.

- O código-fonte de cada componente está no endereço ao lado do nome. Isso vale
  também para os componentes sob a MPL-2.0, usados sem modificação.
  The source code of each component, including the unmodified MPL-2.0 ones, is
  available at the address next to its name.
- librqbit e librqbit-tracker-comms foram modificados. As mudanças estão
  descritas em vendor/*/ENXAMECAST.md, no código-fonte do Enxamecast.
  librqbit and librqbit-tracker-comms were modified; see vendor/*/ENXAMECAST.md
  in the Enxamecast source code.

Arquivo gerado por scripts/licencas.py. Não edite à mão.
"""


def shipped_packages():
    found = {}
    for target in TARGETS:
        meta = json.loads(subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
            cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout)
        packages = {p["id"]: p for p in meta["packages"]}
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        members = set(meta["workspace_members"])
        todo, seen = list(members), set()
        while todo:
            pid = todo.pop()
            if pid in seen:
                continue
            seen.add(pid)
            for dep in nodes[pid]["deps"]:
                if any(k["kind"] is None for k in dep["dep_kinds"]):
                    todo.append(dep["pkg"])
        for pid in seen - members:
            p = packages[pid]
            found[p["name"], p["version"]] = p
    return [found[k] for k in sorted(found)]


def license_texts(p):
    """License texts shipped in the package. If MIT is an option, only that one is kept."""
    root = Path(p["manifest_path"]).parent
    files = [f for f in sorted(root.rglob("*"))
             if f.is_file() and LICENSE_FILE.match(f.name) and f.suffix.lower() not in CODE
             and "webui" not in f.relative_to(root).parts]
    top = [f for f in files if f.parent == root]
    expr = p["license"] or ""
    if "AND" not in expr:
        mit = [f for f in top if re.search(r"mit", f.name, re.I)]
        if mit and re.search(r"\bMIT\b", expr):
            other = re.compile(r"apache|unlicense|zlib|bsl|boost|bsd|0bsd|isc|cc0|lgpl", re.I)
            files = [f for f in files if f not in top or not other.search(f.name)]
    texts = []
    for f in files:
        text = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")
        text = "\n".join(l.rstrip() for l in text.split("\n")).strip("\n")
        if text.strip():
            texts.append(text)
    return texts


def key(text):
    return re.sub(r"\s+", " ", text).strip()


def main():
    packages = shipped_packages()
    groups = {}  # normalized text -> (text, [components])
    missing = []

    def add(text, name):
        names = groups.setdefault(key(text), (text, []))[1]
        if name not in names:
            names.append(name)

    for p in packages:
        texts = license_texts(p)
        if not texts:
            missing.append(p)
        for text in texts:
            add(text, f"{p['name']} {p['version']}")

    def standard(marker):
        full = [t for t, _ in groups.values() if marker(key(t))]
        if not full:
            sys.exit("Texto padrão de licença não encontrado nas dependências")
        return min(full, key=lambda t: (len(t), t))

    # Packages published without the text: use the standard text of the declared license.
    for p in missing:
        name, expr = f"{p['name']} {p['version']}", p["license"] or ""
        if re.search(r"\bMIT\b", expr) and "AND" not in expr:
            who = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in p["authors"])
            add(f"MIT License\n\nCopyright (c) {who or 'the ' + p['name'] + ' authors'}\n\n{MIT}", name)
        elif expr == "Apache-2.0":
            add(standard(lambda t: t.startswith("Apache License Version 2.0")
                         and "END OF TERMS AND CONDITIONS" in t), name)
        elif expr == "MPL-2.0":
            add(standard(lambda t: t.startswith("Mozilla Public License Version 2.0")), name)
        elif expr == "BSD-3-Clause":
            add(standard(lambda t: "Dropbox" in t and "Neither the name" in t), name)
        elif expr == "Zlib":
            who = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in p["authors"])
            body = standard(lambda t: "This software is provided 'as-is'" in t)
            body = body[body.index("This software is provided 'as-is'"):]
            add(f"Copyright (c) {who or 'the ' + p['name'] + ' authors'}\n\n{body}", name)
        else:
            sys.exit(f"{name} ({expr or 'sem licença declarada'}) não traz o texto da licença: "
                     "trate este caso em scripts/licencas.py")

    add(f"MIT License\n\nCopyright (c) The Rust Project Contributors\n\n{MIT}",
        "Biblioteca padrão do Rust / Rust standard library")

    add(WEBVIEW2, "Microsoft WebView2 Loader (Windows)")

    for name, _, _, file in FONTS:
        text = (ROOT / "ui" / "fonts" / file).read_text(encoding="utf-8").replace("\r\n", "\n")
        add("\n".join(l.rstrip() for l in text.split("\n")).strip("\n"), name)

    out = [HEADER, LINE, "COMPONENTES / COMPONENTS", LINE, "",
           "Biblioteca padrão do Rust / Rust standard library - MIT OR Apache-2.0",
           "    https://github.com/rust-lang/rust",
           "Microsoft WebView2 Loader (Windows) - BSD-3-Clause",
           "    https://www.nuget.org/packages/Microsoft.Web.WebView2",
           *FFMPEG]
    for name, expr, url, _ in FONTS:
        out += [f"{name} - {expr}", f"    {url}"]
    for p in packages:
        out += [f"{p['name']} {p['version']} - {p['license']}",
                f"    https://crates.io/crates/{p['name']}/{p['version']}"]
    out += ["", LINE, "TEXTOS DAS LICENÇAS / LICENSE TEXTS", LINE]
    for text, names in sorted(groups.values(), key=lambda g: (g[1][0], g[0])):
        out += ["", LINE, "Usado por / Used by:"] + [f"  - {n}" for n in names] + [LINE, "", text]
    content = "\n".join(out) + "\n"

    if "--check" in sys.argv[1:]:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != content:
            sys.exit(f"{OUT.name} está desatualizado. Rode: python3 scripts/licencas.py")
        print(f"{OUT.name} está em dia ({len(packages)} componentes).")
        return
    OUT.write_text(content, encoding="utf-8", newline="\n")
    print(f"{OUT.name}: {len(packages)} componentes, {len(groups)} textos, "
          f"{len(missing)} sem texto próprio (usado o texto padrão).")


main()
