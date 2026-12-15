#!/usr/bin/env python3
"""
Design Token & Accessibility Guardrail for Voice Harness (DESIGN.md v1.0).

Usage:
    python3 check-design.py --root .
"""

from __future__ import annotations

import argparse
import math
import re
import sys
from pathlib import Path
from typing import Dict, List, Set, Tuple

BANNED_PHRASES = [
    "seamless",
    "revolutionary",
    "supercharge",
    "ai-powered magic",
    "effortless",
]

EXTERNAL_FONT_DOMAINS = [
    "fonts.googleapis.com",
    "fonts.gstatic.com",
    "use.typekit.net",
    "cdn.jsdelivr.net",
    "unpkg.com",
    "cdnjs.cloudflare.com",
]

SPACING_PROPS_RE = re.compile(
    r"(?<![-\w])(padding(?:-(?:top|right|bottom|left|inline|block))?|"
    r"margin(?:-(?:top|right|bottom|left|inline|block))?|"
    r"(?:row-|column-)?gap|scroll-padding(?:-(?:top|bottom))?)\s*:\s*([^;}\n]+)",
    re.IGNORECASE,
)

RADIUS_PROPS_RE = re.compile(
    r"(?<![-\w])(border(?:-(?:top-left|top-right|bottom-left|bottom-right))?-radius)\s*:\s*([^;}\n]+)",
    re.IGNORECASE,
)

HEX_COLOR_RE = re.compile(r"#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3})\b")
PX_VALUE_RE = re.compile(r"(-?\d+(?:\.\d+)?)px\b")


def parse_design_tokens(design_md_path: Path) -> Tuple[Set[str], Set[int], Set[int]]:
    if not design_md_path.exists():
        raise FileNotFoundError(f"Missing DESIGN.md at {design_md_path}")

    text = design_md_path.read_text(encoding="utf-8")
    match = re.search(r"<!--\s*TOKENS\s*(.*?)-->", text, re.DOTALL)
    if not match:
        raise ValueError("Could not find <!-- TOKENS ... --> block in DESIGN.md")

    block = match.group(1)
    allowed_hex: Set[str] = set()
    allowed_radius: Set[int] = set()
    allowed_spacing: Set[int] = set()

    for raw_line in block.splitlines():
        line = raw_line.strip()
        if not line or ":" not in line:
            continue
        key, val = [part.strip() for part in line.split(":", 1)]
        if key in {
            "ground",
            "ink",
            "accent",
            "on-accent",
            "ground-dark",
            "ink-dark",
            "accent-dark",
            "on-accent-dark",
            "color",
        }:
            for token in val.split():
                if token.startswith("#"):
                    allowed_hex.add(normalize_hex(token))
        elif key == "radius":
            for token in val.split():
                allowed_radius.add(int(token))
        elif key == "spacing":
            for token in val.split():
                allowed_spacing.add(int(token))

    return allowed_hex, allowed_radius, allowed_spacing


def normalize_hex(h: str) -> str:
    s = h.strip().lower()
    if len(s) == 4:
        return "#" + "".join(ch * 2 for ch in s[1:])
    return s


def hex_to_rgb(h: str) -> Tuple[float, float, float]:
    s = normalize_hex(h)[1:]
    return (int(s[0:2], 16), int(s[2:4], 16), int(s[4:6], 16))


def blend_rgba_over_rgb(
    fg_rgb: Tuple[float, float, float],
    alpha: float,
    bg_rgb: Tuple[float, float, float],
) -> Tuple[float, float, float]:
    return (
        fg_rgb[0] * alpha + bg_rgb[0] * (1.0 - alpha),
        fg_rgb[1] * alpha + bg_rgb[1] * (1.0 - alpha),
        fg_rgb[2] * alpha + bg_rgb[2] * (1.0 - alpha),
    )


def relative_luminance(rgb: Tuple[float, float, float]) -> float:
    def channel(c: float) -> float:
        v = c / 255.0
        return v / 12.92 if v <= 0.03928 else math.pow((v + 0.055) / 1.055, 2.4)

    r, g, b = channel(rgb[0]), channel(rgb[1]), channel(rgb[2])
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast_ratio(
    c1: Tuple[float, float, float], c2: Tuple[float, float, float]
) -> float:
    l1 = relative_luminance(c1)
    l2 = relative_luminance(c2)
    lighter, darker = (l1, l2) if l1 >= l2 else (l2, l1)
    return (lighter + 0.05) / (darker + 0.05)


def verify_wcag_contrast(errors: List[str]) -> None:
    themes: Dict[str, Dict[str, object]] = {
        "carbon": {
            "light": False,
            "ground": hex_to_rgb("#111316"),
            "surface1": hex_to_rgb("#171a1f"),
            "surface2": hex_to_rgb("#1e2229"),
            "ink_primary": hex_to_rgb("#eceef2"),
            "ink_secondary": hex_to_rgb("#b3bac6"),
            "ink_muted": hex_to_rgb("#959ead"),
        },
        "midnight": {
            "light": False,
            "ground": hex_to_rgb("#10151c"),
            "surface1": hex_to_rgb("#161d27"),
            "surface2": hex_to_rgb("#1d2633"),
            "ink_primary": hex_to_rgb("#edf1f7"),
            "ink_secondary": hex_to_rgb("#b2bfd1"),
            "ink_muted": hex_to_rgb("#94a4ba"),
        },
        "smoke-glass": {
            "light": False,
            "ground": hex_to_rgb("#0d1015"),
            "surface1": blend_rgba_over_rgb((26, 31, 40), 0.76, hex_to_rgb("#0d1015")),
            "surface2": blend_rgba_over_rgb((36, 43, 56), 0.82, hex_to_rgb("#0d1015")),
            "ink_primary": hex_to_rgb("#f1f4f9"),
            "ink_secondary": hex_to_rgb("#bcc6d6"),
            "ink_muted": hex_to_rgb("#9aa7bc"),
        },
        "white-glass": {
            "light": True,
            "ground": hex_to_rgb("#eef1f5"),
            "surface1": blend_rgba_over_rgb((255, 255, 255), 0.76, hex_to_rgb("#eef1f5")),
            "surface2": blend_rgba_over_rgb((244, 247, 251), 0.88, hex_to_rgb("#eef1f5")),
            "ink_primary": hex_to_rgb("#14181f"),
            "ink_secondary": hex_to_rgb("#3e4652"),
            "ink_muted": hex_to_rgb("#555f6e"),
        },
        "paper": {
            "light": True,
            "ground": hex_to_rgb("#f6f4ef"),
            "surface1": hex_to_rgb("#efece4"),
            "surface2": hex_to_rgb("#e6e2d8"),
            "ink_primary": hex_to_rgb("#1b1a17"),
            "ink_secondary": hex_to_rgb("#49463e"),
            "ink_muted": hex_to_rgb("#5c584f"),
        },
    }

    accents_dark = {
        "copper": (hex_to_rgb("#ee9b63"), hex_to_rgb("#1b1008")),
        "teal": (hex_to_rgb("#3dd6be"), hex_to_rgb("#0b1413")),
        "cobalt": (hex_to_rgb("#7aa7f7"), hex_to_rgb("#091322")),
    }
    accents_light = {
        "copper": (hex_to_rgb("#9a4412"), hex_to_rgb("#ffffff")),
        "teal": (hex_to_rgb("#0f6a5e"), hex_to_rgb("#ffffff")),
        "cobalt": (hex_to_rgb("#1d4ed8"), hex_to_rgb("#ffffff")),
    }

    for theme_name, palette in themes.items():
        for surface_name in ("ground", "surface1", "surface2"):
            bg = palette[surface_name]  # type: ignore[index]
            for ink_name in ("ink_primary", "ink_secondary", "ink_muted"):
                fg = palette[ink_name]  # type: ignore[index]
                ratio = contrast_ratio(fg, bg)  # type: ignore[arg-type]
                if ratio < 4.5:
                    errors.append(
                        f"WCAG AA contrast failure in theme '{theme_name}': "
                        f"{ink_name} on {surface_name} = {ratio:.2f}:1 (< 4.5:1)"
                    )

        accent_map = accents_light if palette["light"] else accents_dark
        for accent_name, (fill_rgb, on_fill_rgb) in accent_map.items():
            ratio = contrast_ratio(on_fill_rgb, fill_rgb)
            if ratio < 4.5:
                errors.append(
                    f"WCAG AA accent contrast failure in theme '{theme_name}' / '{accent_name}': "
                    f"on-fill vs fill = {ratio:.2f}:1 (< 4.5:1)"
                )


def collect_frontend_files(root: Path) -> List[Path]:
    ignored_dirs = {"node_modules", "dist", "dist-ssr", "target", ".git"}
    exts = {".css", ".ts", ".tsx", ".html"}
    results: List[Path] = []

    for candidate_root in [root / "src", root / "public", root / "index.html"]:
        if not candidate_root.exists():
            continue
        if candidate_root.is_file():
            results.append(candidate_root)
            continue
        for p in candidate_root.rglob("*"):
            if any(part in ignored_dirs for part in p.parts):
                continue
            if p.is_file() and p.suffix in exts:
                results.append(p)

    return sorted(results)


def strip_comments(content: str, suffix: str) -> str:
    if suffix == ".html":
        return re.sub(r"<!--.*?-->", "", content, flags=re.DOTALL)
    # Strip /* ... */ and // ... comments (preserving http:// / https:// URLs)
    no_block = re.sub(r"/\*.*?\*/", "", content, flags=re.DOTALL)
    return re.sub(r"(?<!:)//[^\n]*", "", no_block)


def scan_file(
    file_path: Path,
    root: Path,
    allowed_hex: Set[str],
    allowed_radius: Set[int],
    allowed_spacing: Set[int],
    errors: List[str],
) -> None:
    rel = file_path.relative_to(root)
    raw = file_path.read_text(encoding="utf-8")
    cleaned = strip_comments(raw, file_path.suffix)
    lowered = cleaned.lower()

    # 1. External font / CDN prohibition
    for domain in EXTERNAL_FONT_DOMAINS:
        if domain in lowered:
            errors.append(f"{rel}: prohibited external font/CDN URL '{domain}'")

    # 2. Banned buzzwords (DESIGN.md §9)
    for phrase in BANNED_PHRASES:
        pattern = r"\b" + re.escape(phrase) + r"\b"
        if re.search(pattern, lowered):
            errors.append(f"{rel}: contains banned word/phrase '{phrase}' (DESIGN.md §9)")

    # 3. Banned gradients & neon glows (DESIGN.md §2)
    if "linear-gradient(" in lowered or "radial-gradient(" in lowered:
        errors.append(f"{rel}: gradients are prohibited by DESIGN.md §2")
    if "background-clip: text" in lowered or "-webkit-background-clip: text" in lowered:
        errors.append(f"{rel}: gradient-clipped text is prohibited by DESIGN.md §2")

    # 4. Hex colours strictly inside DESIGN.md <!-- TOKENS -->
    for match in HEX_COLOR_RE.finditer(cleaned):
        raw_hex = match.group(0)
        if len(raw_hex) == 9:
            # #rrggbbaa -> check base #rrggbb
            norm = normalize_hex(raw_hex[:7])
        else:
            norm = normalize_hex(raw_hex)
        if norm not in allowed_hex:
            errors.append(
                f"{rel}: hex colour '{raw_hex}' ('{norm}') is not in DESIGN.md <!-- TOKENS -->"
            )

    # 5. CSS spacing scale & border-radius checks (for .css and inline CSS blocks)
    if file_path.suffix in {".css", ".html"}:
        for match in SPACING_PROPS_RE.finditer(cleaned):
            prop_name, value_expr = match.group(1), match.group(2)
            for px_match in PX_VALUE_RE.finditer(value_expr):
                val_num = float(px_match.group(1))
                if not val_num.is_integer() or int(abs(val_num)) not in allowed_spacing:
                    errors.append(
                        f"{rel}: off-scale spacing '{prop_name}: {value_expr.strip()}' "
                        f"({px_match.group(0)} not in {sorted(allowed_spacing)})"
                    )

        for match in RADIUS_PROPS_RE.finditer(cleaned):
            prop_name, value_expr = match.group(1), match.group(2)
            stripped = value_expr.strip()
            if stripped == "50%":
                continue
            for px_match in PX_VALUE_RE.finditer(stripped):
                val_num = float(px_match.group(1))
                if not val_num.is_integer() or int(val_num) not in allowed_radius:
                    errors.append(
                        f"{rel}: off-scale radius '{prop_name}: {stripped}' "
                        f"({px_match.group(0)} not in {sorted(allowed_radius)})"
                    )


def main() -> int:
    parser = argparse.ArgumentParser(description="Check DESIGN.md v1.0 token compliance.")
    parser.add_argument("--root", default=".", help="Repository root directory")
    args = parser.parse_args()

    root = Path(args.root).resolve()
    design_md = root / "DESIGN.md"

    try:
        allowed_hex, allowed_radius, allowed_spacing = parse_design_tokens(design_md)
    except Exception as exc:  # noqa: BLE001
        print(f"[check-design] ERROR: {exc}", file=sys.stderr)
        return 1

    errors: List[str] = []

    # Verify WCAG AA contrast across all 5 themes and 3 signal accents
    verify_wcag_contrast(errors)

    # Verify self-hosted font files exist
    for font_rel in ("public/fonts/InterVariable.ttf", "public/fonts/DejaVuSansMono.ttf"):
        if not (root / font_rel).exists():
            errors.append(f"Missing required self-hosted font file: {font_rel}")

    files = collect_frontend_files(root)
    if not files:
        errors.append("No frontend files found under src/ or index.html to scan")

    for file_path in files:
        scan_file(file_path, root, allowed_hex, allowed_radius, allowed_spacing, errors)

    if errors:
        print(f"[check-design] FAILED with {len(errors)} violation(s):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"[check-design] OK — scanned {len(files)} frontend file(s), "
        f"{len(allowed_hex)} allowed hex tokens, 5 themes × 3 accents WCAG AA verified."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
