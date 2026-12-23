"""Troca o motor (libnativo.dylib) de um IPA já pronto, sem Mac. O programa que instala o IPA assina tudo de novo.

Uso: python trocar_motor.py <ld64.lld> <libnativo.a> <ipa de base> <ipa novo>
Só serve quando AppNativo/ não mudou desde o IPA de base.
"""
import os
import subprocess
import sys
import tempfile
import zipfile

MOTOR = "Payload/EclipseNinja.app/Frameworks/libnativo.dylib"
# O mínimo que o ligador exige da biblioteca do sistema; os outros símbolos são achados ao abrir o app.
SISTEMA = """--- !tapi-tbd
tbd-version:     4
targets:         [ arm64-ios ]
install-name:    '/usr/lib/libSystem.B.dylib'
exports:
  - targets:     [ arm64-ios ]
    symbols:     [ dyld_stub_binder ]
...
"""

ligador, biblioteca, base, novo = sys.argv[1:]
with tempfile.TemporaryDirectory() as pasta:
    sistema, saida = os.path.join(pasta, "libSystem.tbd"), os.path.join(pasta, "libnativo.dylib")
    with open(sistema, "w", encoding="ascii") as arquivo:
        arquivo.write(SISTEMA)
    subprocess.run([
        ligador, "-dylib", "-arch", "arm64", "-platform_version", "ios", "16.0", "18.0",
        "-undefined", "dynamic_lookup", "-all_load", "-dead_strip", "-S", "-x", "-adhoc_codesign",
        "-install_name", "@rpath/libnativo.dylib", "-exported_symbol", "_en_*",
        "-o", saida, biblioteca, sistema,
    ], check=True)
    with open(saida, "rb") as arquivo:
        motor = arquivo.read()

with zipfile.ZipFile(base) as antigo:
    if MOTOR not in antigo.namelist():
        sys.exit("O IPA de base não tem o motor separado.")
    with zipfile.ZipFile(novo, "w", zipfile.ZIP_DEFLATED) as destino:
        for item in antigo.infolist():
            destino.writestr(item, motor if item.filename == MOTOR else antigo.read(item), zipfile.ZIP_DEFLATED)
print("pronto:", novo, os.path.getsize(novo), "bytes")
