"""Static localized pages: one per app language code, with hreflang/canonical."""
import pathlib, re, sys
CODES = "en ar de es fa fi fr he hi hu it ja ka ko nl pl pt-BR ru sv tr uk ur zh".split()
RTL = {"ar", "fa", "he", "ur"}
ROOT = pathlib.Path(__file__).resolve().parents[2]
SITE = ROOT / ("website" if (ROOT / "website").is_dir() else "site")
def main():
    errors = []
    for code in CODES:
        page = SITE / code / "index.html"
        if not page.is_file():
            errors.append(f"missing {page}"); continue
        html = page.read_text(encoding="utf-8")
        if f'<html lang="{code}" dir="{"rtl" if code in RTL else "ltr"}">' not in html:
            errors.append(f"{code}: lang/dir")
        if f'<link rel="canonical" href="https://notecraft.cloud/{code}/">' not in html:
            errors.append(f"{code}: canonical")
        for other in CODES:
            if f'hreflang="{other}" href="https://notecraft.cloud/{other}/"' not in html:
                errors.append(f"{code}: hreflang {other}")
        if 'hreflang="x-default" href="https://notecraft.cloud/"' not in html:
            errors.append(f"{code}: x-default")
        if "KZfCj8SDr" in html:
            errors.append(f"{code}: expired Discord invite")
        if "https://discord.gg/63P7scMPyt" not in html:
            errors.append(f"{code}: Discord invite")
        # Picker matches the app: globe + badge, Automatic first, badge +
        # native name per language, plain links (no inline script).
        if "onchange=" in html or "<select" in html:
            errors.append(f"{code}: picker must be plain links")
        if 'class="language-picker"' not in html or "Automatic:" not in html:
            errors.append(f"{code}: picker Automatic")
        if html.index("Automatic:") > html.index('href="../en/"'):
            errors.append(f"{code}: Automatic not first")
        badge = "PT" if code == "pt-BR" else code.upper()
        if f"<span>{badge}</span></summary>" not in html:
            errors.append(f"{code}: picker badge {badge}")
        if 'href="../pt-BR/" lang="pt-BR"' not in html or ">PT</span>" not in html:
            errors.append(f"{code}: pt-BR link/badge")
        if "中文（简体）" not in html:
            errors.append(f"{code}: zh native name")
    sitemap = SITE / "sitemap.xml"
    if not sitemap.is_file() or sitemap.read_text(encoding="utf-8").count("<url>") != len(CODES) + 1:
        errors.append("sitemap url count")
    if errors:
        print("\n".join(errors)); return 1
    print(f"localized pages ok: {len(CODES)} codes")
    return 0
if __name__ == "__main__":
    sys.exit(main())
