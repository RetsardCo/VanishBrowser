"""Embed the Vanish icon and VERSIONINFO into a Windows executable.

The CEF bootstrap executable is a prebuilt file from the CEF distribution. This
script copies it to the output path and writes the application icon (RT_ICON +
RT_GROUP_ICON) and version resource (RT_VERSION) with the Win32 resource API.

Usage: python scripts/embed_exe_resources.py <src.exe> <dst.exe> <icon.ico>
Requires: pywin32 (win32api).
"""

import struct
import sys

import win32api


RT_ICON = 3
RT_GROUP_ICON = 14
RT_VERSION = 16

VERSION = (0, 2, 2, 0)
STRING_TABLE_LANG = 0x0409
STRING_TABLE_CODEPAGE = 0x04B0  # 1200 = Unicode


def read_ico(path):
    """Return (entries, images) from an .ico file. Each entry is a dict."""
    with open(path, "rb") as f:
        data = f.read()
    reserved, kind, count = struct.unpack_from("<HHH", data, 0)
    if reserved != 0 or kind != 1:
        raise ValueError("not an .ico file")
    entries = []
    images = []
    for i in range(count):
        off = 6 + i * 16
        w, h, colors, rsv, planes, bits, size, img_off = struct.unpack_from("<BBBBHHII", data, off)
        entries.append(
            {
                "width": w,
                "height": h,
                "colors": colors,
                "reserved": rsv,
                "planes": planes,
                "bits": bits,
                "size": size,
            }
        )
        images.append(data[img_off : img_off + size])
    return entries, images


def build_group_icon(entries):
    """GRPICONDIR + GRPICONDIRENTRY[] (without the image data)."""
    out = struct.pack("<HHH", 0, 1, len(entries))
    for i, e in enumerate(entries, start=1):
        out += struct.pack(
            "<BBBBHHIH",
            e["width"],
            e["height"],
            e["colors"],
            e["reserved"],
            e["planes"] or 1,
            e["bits"] or 32,
            e["size"],
            i,
        )
    return out


def pad4(data):
    return data + b"\x00" * ((4 - len(data) % 4) % 4)


def utf16z(s):
    return (s + "\x00").encode("utf-16-le")


def vs_node(key, value_bytes, value_length, node_type, children=b""):
    """One VS_VERSIONINFO node, padded to a DWORD boundary."""
    info = struct.pack("<HHH", 0, value_length, node_type) + utf16z(key)
    data = pad4(info) + value_bytes + children
    return pad4(struct.pack("<H", len(data)) + data[2:])


def build_version_info(strings):
    major, minor, build, rev = VERSION
    fixed = struct.pack(
        "<13I",
        0xFEEF04BD,  # dwSignature
        0x00010000,  # dwStrucVersion
        (major << 16) | minor,
        (build << 16) | rev,
        (major << 16) | minor,
        (build << 16) | rev,
        0x3F,  # dwFileFlagsMask
        0x0,  # dwFileFlags
        0x00040004,  # dwFileOS = VOS_NT_WINDOWS32
        0x00000001,  # dwFileType = VFT_APP
        0x0,  # dwFileSubtype
        0x0,
        0x0,
    )
    # String nodes: wValueLength counts UTF-16 code units (with terminator).
    string_nodes = b"".join(
        vs_node(k, utf16z(v), len(v) + 1, 1) for k, v in strings
    )
    string_table = vs_node("040904b0", b"", 0, 1, string_nodes)
    string_file_info = vs_node("StringFileInfo", b"", 0, 1, string_table)
    translation = struct.pack("<HH", STRING_TABLE_LANG, STRING_TABLE_CODEPAGE)
    var = vs_node("Translation", translation, 4, 0)
    var_file_info = vs_node("VarFileInfo", b"", 0, 1, var)
    return vs_node(
        "VS_VERSION_INFO", fixed, len(fixed), 0, string_file_info + var_file_info
    )


def patch_exe(src, dst, ico_path, strings):
    entries, images = read_ico(ico_path)
    group = build_group_icon(entries)
    version = build_version_info(strings)

    with open(src, "rb") as f:
        raw = f.read()
    with open(dst, "wb") as f:
        f.write(raw)

    handle = win32api.BeginUpdateResource(dst, False)
    try:
        for i, image in enumerate(images, start=1):
            win32api.UpdateResource(handle, RT_ICON, i, image, STRING_TABLE_LANG)
        # ID 1 is the first icon group; 32512 (MAINICON) replaces the CEF
        # bootstrap icon group so Explorer and the title bar show the Vanish icon.
        win32api.UpdateResource(handle, RT_GROUP_ICON, 1, group, STRING_TABLE_LANG)
        win32api.UpdateResource(handle, RT_GROUP_ICON, 32512, group, STRING_TABLE_LANG)
        win32api.UpdateResource(handle, RT_VERSION, 1, version, STRING_TABLE_LANG)
    except Exception:
        win32api.EndUpdateResource(handle, True)
        raise
    win32api.EndUpdateResource(handle, False)


def main():
    if len(sys.argv) != 4:
        print("usage: embed_exe_resources.py <src.exe> <dst.exe> <icon.ico>")
        return 2
    src, dst, ico = sys.argv[1:4]
    major, minor, build, rev = VERSION
    version_text = f"{major}.{minor}.{build}.{rev}"
    strings = [
        ("CompanyName", "Vanish Browser Project"),
        ("FileDescription", "Vanish Browser"),
        ("FileVersion", version_text),
        ("InternalName", "VanishBrowser"),
        ("LegalCopyright", "Copyright (c) 2026 Vanish Browser Project. MIT License."),
        ("OriginalFilename", "VanishBrowser.exe"),
        ("ProductName", "Vanish Browser"),
        ("ProductVersion", f"{major}.{minor}.{build}"),
    ]
    patch_exe(src, dst, ico, strings)
    print(f"resources embedded: {dst}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
