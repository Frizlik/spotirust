#!/usr/bin/env python3
"""Patch a compiled iOS .app bundle for SpotiRust and package it into an .ipa.

Usage:
    python3 ios_patch/patch_ios_bundle.py <app_dir> <output_ipa> <version> <icon_png> [widget_appex_dir]
"""

from __future__ import annotations

import os
import plistlib
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile


def find_executable_name(app_dir: str, existing_name: str | None) -> str:
    if existing_name and os.path.isfile(os.path.join(app_dir, existing_name)):
        return existing_name

    skip_names = {"Info.plist", "PkgInfo", "embedded.mobileprovision"}
    candidates = []
    for entry in os.listdir(app_dir):
        full = os.path.join(app_dir, entry)
        if not os.path.isfile(full) or entry in skip_names:
            continue
        if "." in entry:
            continue
        candidates.append((entry, os.path.getsize(full)))

    if not candidates:
        return existing_name or "spotirust"

    # Prefer exact match for spotirust/SpotiRust, otherwise largest extensionless file.
    for name, _ in candidates:
        if name.lower() in {"spotirust", "spotify"}:
            return name
    candidates.sort(key=lambda item: item[1], reverse=True)
    return candidates[0][0]


def generate_ios_icons(app_dir: str, icon_png: str) -> tuple[list[str], list[str]]:
    if not icon_png or not os.path.isfile(icon_png):
        return [], []
    if shutil.which("sips") is None:
        return [], []

    iphone_specs = [
        ("AppIcon60x60@2x.png", 120),
        ("AppIcon60x60@3x.png", 180),
    ]
    ipad_specs = [
        ("AppIcon76x76@2x~ipad.png", 152),
    ]

    iphone_files = []
    ipad_files = []
    for filename, size in iphone_specs + ipad_specs:
        out_path = os.path.join(app_dir, filename)
        res = subprocess.run(
            ["sips", "-z", str(size), str(size), icon_png, "--out", out_path],
            capture_output=True,
            text=True,
            check=False,
        )
        if res.returncode == 0 and os.path.isfile(out_path):
            if filename.endswith("~ipad.png"):
                ipad_files.append(filename.removesuffix(".png"))
            else:
                iphone_files.append(filename.removesuffix(".png"))
    return iphone_files, ipad_files


def patch_info_plist(app_dir: str, version: str, icon_png: str) -> str:
    plist_path = os.path.join(app_dir, "Info.plist")
    plist = {}
    if os.path.isfile(plist_path):
        try:
            with open(plist_path, "rb") as f:
                loaded = plistlib.load(f)
                if isinstance(loaded, dict):
                    plist = loaded
        except Exception as exc:
            print(f"Warning: could not parse existing Info.plist ({exc}); regenerating cleanly", file=sys.stderr)
            plist = {}

    exe_name = find_executable_name(app_dir, plist.get("CFBundleExecutable"))

    plist.update(
        {
            "CFBundleDisplayName": "SpotiRust",
            "CFBundleName": "SpotiRust",
            "CFBundleIdentifier": "com.local.spotirust",
            "CFBundleExecutable": exe_name,
            "CFBundleShortVersionString": version,
            "CFBundleVersion": version,
            "CFBundlePackageType": "APPL",
            "CFBundleInfoDictionaryVersion": plist.get("CFBundleInfoDictionaryVersion", "6.0"),
            "LSRequiresIPhoneOS": True,
            "MinimumOSVersion": "15.0",
            "DTPlatformName": "iphoneos",
            "UIDeviceFamily": [1, 2],
            "UILaunchScreen": {},
            "UIBackgroundModes": ["audio"],
            "CFBundleURLTypes": [
                {
                    "CFBundleTypeRole": "Editor",
                    "CFBundleURLName": "com.local.spotirust",
                    "CFBundleURLSchemes": ["spotirust"],
                }
            ],
            "NSAppTransportSecurity": {
                "NSAllowsLocalNetworking": True,
                "NSAllowsArbitraryLoads": True,
            },
            "UIStatusBarStyle": "UIStatusBarStyleLightContent",
            "UIViewControllerBasedStatusBarAppearance": False,
            "UISupportedInterfaceOrientations": [
                "UIInterfaceOrientationPortrait",
                "UIInterfaceOrientationLandscapeLeft",
                "UIInterfaceOrientationLandscapeRight",
            ],
        }
    )

    iphone_icons, ipad_icons = generate_ios_icons(app_dir, icon_png)
    if iphone_icons:
        plist["CFBundleIcons"] = {
            "CFBundlePrimaryIcon": {
                "CFBundleIconFiles": iphone_icons,
                "CFBundleIconName": "AppIcon",
            }
        }
    if ipad_icons:
        plist["CFBundleIcons~ipad"] = {
            "CFBundlePrimaryIcon": {
                "CFBundleIconFiles": iphone_icons + ipad_icons,
                "CFBundleIconName": "AppIcon",
            }
        }

    with open(plist_path, "wb") as f:
        plistlib.dump(plist, f, sort_keys=False)

    return exe_name


def pack_ipa(app_dir: str, output_ipa: str, exe_name: str, widget_appex_dir: str | None = None) -> None:
    out_parent = os.path.dirname(os.path.abspath(output_ipa))
    if out_parent:
        os.makedirs(out_parent, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix="spotirust_ipa_") as tmp_root:
        payload_dir = os.path.join(tmp_root, "Payload")
        target_app = os.path.join(payload_dir, "SpotiRust.app")
        os.makedirs(payload_dir, exist_ok=True)
        shutil.copytree(app_dir, target_app, symlinks=True)

        exec_rels = {f"Payload/SpotiRust.app/{exe_name}"}
        if widget_appex_dir and os.path.isdir(widget_appex_dir):
            plugins_dir = os.path.join(target_app, "PlugIns")
            os.makedirs(plugins_dir, exist_ok=True)
            appex_name = os.path.basename(os.path.normpath(widget_appex_dir))
            if not appex_name.endswith(".appex"):
                appex_name = "SpotiRustWidget.appex"
            dst_appex = os.path.join(plugins_dir, appex_name)
            if os.path.exists(dst_appex):
                shutil.rmtree(dst_appex)
            shutil.copytree(widget_appex_dir, dst_appex, symlinks=True)
            widget_bin_name = appex_name.removesuffix(".appex")
            exec_rels.add(f"Payload/SpotiRust.app/PlugIns/{appex_name}/{widget_bin_name}")

        with zipfile.ZipFile(output_ipa, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
            for root, dirs, files in os.walk(payload_dir):
                dirs.sort()
                files.sort()
                for d in dirs:
                    abs_d = os.path.join(root, d)
                    rel_d = os.path.relpath(abs_d, tmp_root).replace(os.sep, "/") + "/"
                    info = zipfile.ZipInfo(rel_d)
                    info.create_system = 3  # Unix
                    info.external_attr = (stat.S_IFDIR | 0o755) << 16
                    zf.writestr(info, b"")
                for fn in files:
                    abs_f = os.path.join(root, fn)
                    rel_f = os.path.relpath(abs_f, tmp_root).replace(os.sep, "/")
                    if os.path.islink(abs_f):
                        link_target = os.readlink(abs_f)
                        info = zipfile.ZipInfo(rel_f)
                        info.create_system = 3
                        info.external_attr = (stat.S_IFLNK | 0o777) << 16
                        zf.writestr(info, link_target.encode("utf-8"))
                        continue

                    mode = 0o755 if rel_f in exec_rels else (stat.S_IMODE(os.stat(abs_f).st_mode) or 0o644)
                    if os.name == "nt" and rel_f not in exec_rels:
                        mode = 0o644

                    info = zipfile.ZipInfo(rel_f)
                    info.create_system = 3  # Unix
                    info.external_attr = (stat.S_IFREG | mode) << 16
                    with open(abs_f, "rb") as fp:
                        zf.writestr(info, fp.read(), compress_type=zipfile.ZIP_DEFLATED)


def main() -> int:
    if len(sys.argv) < 5:
        print(
            "Usage: python3 ios_patch/patch_ios_bundle.py <app_dir> <output_ipa> <version> <icon_png> [widget_appex_dir]",
            file=sys.stderr,
        )
        return 2

    app_dir, output_ipa, version, icon_png = sys.argv[1:5]
    widget_appex_dir = sys.argv[5] if len(sys.argv) >= 6 and sys.argv[5].strip() else None
    if not os.path.isdir(app_dir):
        print(f"Error: app_dir not found: {app_dir}", file=sys.stderr)
        return 1

    exe_name = patch_info_plist(app_dir, version, icon_png)
    pack_ipa(app_dir, output_ipa, exe_name, widget_appex_dir)
    size_mb = os.path.getsize(output_ipa) / (1024 * 1024)
    widget_note = f", widget={os.path.basename(widget_appex_dir)}" if widget_appex_dir and os.path.isdir(widget_appex_dir) else ""
    print(f"Patched Info.plist (executable={exe_name}{widget_note}) and built {output_ipa} ({size_mb:.2f} MB)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
