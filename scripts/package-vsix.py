#!/usr/bin/env python3
"""Package editors/vscode into dist/pmd-<version>.vsix.

A .vsix is a zip with [Content_Types].xml, extension.vsixmanifest,
and the extension files under extension/. Built with the Python
stdlib only (no vsce / npm dependency), deterministically: fixed
timestamps and sorted entries, so identical inputs give identical
bytes. The version comes from editors/vscode/package.json and must
match Cargo.toml (scripts/check-agent-pack.py gates that).

Usage: scripts/package-vsix.py [output.vsix]
"""
import json
import os
import sys
import zipfile
from xml.sax.saxutils import escape

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXT = os.path.join(ROOT, "editors", "vscode")
FIXED_DATE = (2026, 1, 1, 0, 0, 0)

CONTENT_TYPES = """<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="json" ContentType="application/json"/><Default Extension="js" ContentType="application/javascript"/><Default Extension="md" ContentType="text/markdown"/><Default Extension="png" ContentType="image/png"/><Default Extension="vsixmanifest" ContentType="text/xml"/></Types>
"""

MANIFEST = """<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="{name}" Version="{version}" Publisher="{publisher}"/>
    <DisplayName>{display}</DisplayName>
    <Description xml:space="preserve">{description}</Description>
    <Tags>pmd,programming language,mcp,ai agents,compiler,lsp</Tags>
    <Categories>Programming Languages,Linters,Formatters,Snippets,AI,Chat</Categories>
    <GalleryFlags>Public</GalleryFlags>
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="^1.102.0"/>
      <Property Id="Microsoft.VisualStudio.Code.ExtensionDependencies" Value=""/>
      <Property Id="Microsoft.VisualStudio.Code.ExtensionPack" Value=""/>
      <Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="workspace"/>
      <Property Id="Microsoft.VisualStudio.Code.LocalizedLanguages" Value=""/>
      <Property Id="Microsoft.VisualStudio.Services.Links.Source" Value="https://github.com/PMD-Lang/pmd"/>
      <Property Id="Microsoft.VisualStudio.Services.Links.Getstarted" Value="https://pmdlang.com/mcp/"/>
      <Property Id="Microsoft.VisualStudio.Services.Links.GitHub" Value="https://github.com/PMD-Lang/pmd"/>
      <Property Id="Microsoft.VisualStudio.Services.Links.Support" Value="https://github.com/PMD-Lang/pmd/issues"/>
      <Property Id="Microsoft.VisualStudio.Services.Branding.Color" Value="#0b1220"/>
      <Property Id="Microsoft.VisualStudio.Services.Branding.Theme" Value="dark"/>
    </Properties>
    <License>extension/LICENSE-MIT</License>
    <Icon>extension/icon.png</Icon>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code"/>
  </Installation>
  <Dependencies/>
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Content.Changelog" Path="extension/CHANGELOG.md" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Content.License" Path="extension/LICENSE-MIT" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Icons.Default" Path="extension/icon.png" Addressable="true"/>
  </Assets>
</PackageManifest>
"""


def main():
    with open(os.path.join(EXT, "package.json"), encoding="utf-8") as f:
        pkg = json.load(f)
    version = pkg["version"]
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
        ROOT, "dist", f"pmd-{version}.vsix")
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    manifest = MANIFEST.format(
        name=escape(pkg["name"]), version=escape(version),
        publisher=escape(pkg["publisher"]),
        display=escape(pkg["displayName"]),
        description=escape(pkg["description"]))
    entries = []
    for dirpath, dirnames, filenames in os.walk(EXT):
        dirnames[:] = sorted(d for d in dirnames if d != "node_modules")
        for name in sorted(filenames):
            if name.endswith(".vsix") or name == ".vscodeignore":
                continue
            full = os.path.join(dirpath, name)
            arc = "extension/" + os.path.relpath(full, EXT)
            entries.append((arc, full))
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for arc, data in (("[Content_Types].xml", CONTENT_TYPES),
                          ("extension.vsixmanifest", manifest)):
            info = zipfile.ZipInfo(arc, FIXED_DATE)
            info.external_attr = 0o644 << 16
            z.writestr(info, data)
        for arc, full in sorted(entries):
            info = zipfile.ZipInfo(arc, FIXED_DATE)
            info.external_attr = 0o644 << 16
            with open(full, "rb") as f:
                z.writestr(info, f.read())
    print(f"built {out} ({os.path.getsize(out)} bytes, "
          f"{len(entries) + 2} entries)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
