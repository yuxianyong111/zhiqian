#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""从设计稿生成纸签所需的应用图标资源（纯标准库，不依赖 Pillow）。

用法:
    python tools/make_icons.py [--source <设计稿.png>] [--out <rust-app/assets>]

产物:
    rust-app/assets/icon_256.rgba  窗口图标 / 安装程序显示（256x256 RGBA 原始像素）
    rust-app/assets/icon_48.rgba   托盘图标（48x48）
    rust-app/assets/icon_32.rgba   托盘图标备用（32x32）
    rust-app/assets/app.ico        多尺寸 ICO（16/32/48/64 BMP + 256 PNG）
    assets/logo.png                仓库/文档用 512x512 PNG

设计稿必须是 8 位 RGB / RGBA、非隔行 PNG，且边长能被 256 整除（1536 正好）。
缩小采用整数块面积平均（box filter），像素边缘干净、缩略图不发糊。
"""

import argparse
import os
import struct
import sys
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_SOURCE = r"D:\软件安装文件夹\doubao\Rust 简约 Markdown 笔记工具设计.png"
DEFAULT_OUT = os.path.join(ROOT, "rust-app", "assets")
LOGO_OUT = os.path.join(ROOT, "assets", "logo.png")


def paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def decode_png_rgb(data: bytes):
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG file")
    pos = 8
    width = height = bit_depth = color_type = interlace = None
    idat = bytearray()
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos : pos + 4])
        tag = data[pos + 4 : pos + 8]
        chunk = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if tag == b"IHDR":
            width, height, bit_depth, color_type, _c, _f, interlace = struct.unpack(">IIBBBBB", chunk)
        elif tag == b"IDAT":
            idat.extend(chunk)
        elif tag == b"IEND":
            break
    if bit_depth != 8 or interlace != 0 or color_type not in (2, 6):
        raise ValueError(
            f"unsupported PNG (bit_depth={bit_depth}, color_type={color_type}, interlace={interlace})"
        )
    bpp = 3 if color_type == 2 else 4
    stride = width * bpp
    raw = zlib.decompress(bytes(idat))
    if len(raw) != (stride + 1) * height:
        raise ValueError("unexpected PNG payload size")
    rows = []
    prev = bytearray(stride)
    for y in range(height):
        base = y * (stride + 1)
        ftype = raw[base]
        line = bytearray(raw[base + 1 : base + 1 + stride])
        if ftype == 0:
            pass
        elif ftype == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 0xFF
        elif ftype == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif ftype == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                up_left = prev[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + paeth(left, prev[i], up_left)) & 0xFF
        else:
            raise ValueError(f"bad PNG filter {ftype}")
        rows.append(line)
        prev = line
    # 输出 RGBA 行（alpha 固定 255；源图不透明）
    out = []
    if bpp == 4:
        out = rows
    else:
        for line in rows:
            rgba = bytearray(width * 4)
            rgba[0::4] = line[0::3]
            rgba[1::4] = line[1::3]
            rgba[2::4] = line[2::3]
            rgba[3::4] = b"\xff" * width
            out.append(rgba)
    return width, height, out


def box_resize(width: int, height: int, rows, size: int) -> bytes:
    """整数倍面积平均缩小到 size x size，返回 RGBA bytes。"""
    if width % size != 0 or height % size != 0:
        raise ValueError(f"source {width}x{height} cannot be evenly divided into {size}")
    fx, fy = width // size, height // size
    n = fx * fy
    out = bytearray(size * size * 4)
    for oy in range(size):
        src_rows = rows[oy * fy : (oy + 1) * fy]
        for ox in range(size):
            r = g = b = 0
            x0 = ox * fx
            for line in src_rows:
                seg = line[x0 * 4 : (x0 + fx) * 4]
                r += sum(seg[0::4])
                g += sum(seg[1::4])
                b += sum(seg[2::4])
            i = (oy * size + ox) * 4
            out[i] = (r + n // 2) // n
            out[i + 1] = (g + n // 2) // n
            out[i + 2] = (b + n // 2) // n
            out[i + 3] = 255
    return bytes(out)


def png_chunk(tag: bytes, payload: bytes) -> bytes:
    return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF)


def encode_png_rgba(width: int, height: int, rgba: bytes) -> bytes:
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + png_chunk(b"IEND", b"")
    )


def bmp_entry_for_ico(size: int, rgba: bytes) -> bytes:
    """ICO 内嵌的 32 位 BGRA DIB（自底向上）+ 全零 AND 掩码。"""
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    xor = bytearray(size * size * 4)
    for y in range(size):
        src_row = (size - 1 - y) * size * 4  # bottom-up
        for x in range(size):
            i = src_row + x * 4
            o = (y * size + x) * 4
            xor[o] = rgba[i + 2]
            xor[o + 1] = rgba[i + 1]
            xor[o + 2] = rgba[i]
            xor[o + 3] = rgba[i + 3]
    mask_row = ((size + 31) // 32) * 4
    mask = bytes(mask_row * size)
    return header + bytes(xor) + mask


def build_ico(images: dict) -> bytes:
    entries = []
    blob = bytearray()
    header_size = 6 + 16 * len(images)
    for size in sorted(images):
        rgba = images[size]
        if size >= 256:
            data = encode_png_rgba(size, size, rgba)
        else:
            data = bmp_entry_for_ico(size, rgba)
        w = 0 if size >= 256 else size
        h = 0 if size >= 256 else size
        entries.append(struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(data), header_size + len(blob)))
        blob.extend(data)
    return struct.pack("<HHH", 0, 1, len(images)) + b"".join(entries) + bytes(blob)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--source", default=DEFAULT_SOURCE)
    ap.add_argument("--out", default=DEFAULT_OUT)
    args = ap.parse_args()

    with open(args.source, "rb") as f:
        data = f.read()
    w, h, rows = decode_png_rgb(data)
    print(f"source: {args.source} ({w}x{h})")
    if w != h or w < 512 or w % 256 != 0:
        raise SystemExit("设计稿需为正方形且边长能被 256 整除（推荐 1024 或 1536）")

    os.makedirs(args.out, exist_ok=True)
    os.makedirs(os.path.dirname(LOGO_OUT), exist_ok=True)

    sizes = [16, 32, 48, 64, 256]
    images = {s: box_resize(w, h, rows, s) for s in sizes}

    for s in (256, 48, 32):
        path = os.path.join(args.out, f"icon_{s}.rgba")
        with open(path, "wb") as f:
            f.write(images[s])
        print("wrote", path, len(images[s]), "bytes")

    ico_path = os.path.join(args.out, "app.ico")
    with open(ico_path, "wb") as f:
        f.write(build_ico(images))
    print("wrote", ico_path, os.path.getsize(ico_path), "bytes")

    logo = box_resize(w, h, rows, 512)
    with open(LOGO_OUT, "wb") as f:
        f.write(encode_png_rgba(512, 512, logo))
    print("wrote", LOGO_OUT, os.path.getsize(LOGO_OUT), "bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
