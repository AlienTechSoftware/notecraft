"""Static localized pages: one per app language code, with hreflang/canonical."""
import json, pathlib, sys, xml.etree.ElementTree as ET
from html.parser import HTMLParser
CODES = "en ar de es fa fi fr he hi hu it ja ka ko nl pl pt-BR ru sv tr uk ur zh".split()
RTL = {"ar", "fa", "he", "ur"}
ROOT = pathlib.Path(__file__).resolve().parents[2]
SITE = ROOT / ("website" if (ROOT / "website").is_dir() else "site")

class PickerLinks(HTMLParser):
    """Links inside details.language-picker; comments create no elements."""
    def __init__(self):
        super().__init__(); self.depth = 0; self.links = []
    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "details" and "language-picker" in a.get("class", ""):
            self.depth = 1
        elif self.depth:
            self.depth += 1
            if tag == "a":
                self.links.append(a)
    def handle_endtag(self, tag):
        if self.depth:
            self.depth -= 1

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
        if f'<meta property="og:url" content="https://notecraft.cloud/{code}/">' not in html:
            errors.append(f"{code}: og:url must match canonical")
        # Translated copy: no English fallback, and the title is not the English title.
        if code != "en":
            if '<main lang="en"' in html or '<footer lang="en"' in html:
                errors.append(f"{code}: English fallback marker on main or footer")
            if "<title>NoteCraft: open-source note-taking and organization app</title>" in html:
                errors.append(f"{code}: title is still English")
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
        if 'class="language-picker"' not in html or 'class="language-auto"' not in html:
            errors.append(f"{code}: picker Automatic")
        if html.index('class="language-auto"') > html.index('href="../en/"'):
            errors.append(f"{code}: Automatic not first")
        badge = "PT" if code == "pt-BR" else code.upper()
        if f"<span>{badge}</span></summary>" not in html:
            errors.append(f"{code}: picker badge {badge}")
        if 'href="../pt-BR/" lang="pt-BR"' not in html or ">PT</span>" not in html:
            errors.append(f"{code}: pt-BR link/badge")
        picker = PickerLinks(); picker.feed(html)
        hrefs = [a.get("href") for a in picker.links]
        if hrefs != ["../?lang=auto"] + [f"../{c}/" for c in CODES]:
            errors.append(f"{code}: picker link targets {hrefs}")
        current = [a.get("href") for a in picker.links if a.get("aria-current") == "true"]
        if current != [f"../{code}/"]:
            errors.append(f"{code}: picker aria-current {current}")
        if "中文（简体）" not in html:
            errors.append(f"{code}: zh native name")
    # Sitemap: every entry's location and alternate mapping, exactly.
    sitemap = SITE / "sitemap.xml"
    if not sitemap.is_file():
        errors.append("sitemap missing")
    else:
        ns = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9", "x": "http://www.w3.org/1999/xhtml"}
        try:
            entries = ET.parse(sitemap).getroot().findall("s:url", ns)
        except ET.ParseError as e:
            entries = []; errors.append(f"sitemap parse: {e}")
        want_locs = ["https://notecraft.cloud/"] + [f"https://notecraft.cloud/{c}/" for c in CODES]
        want_alts = {c: f"https://notecraft.cloud/{c}/" for c in CODES}
        want_alts["x-default"] = "https://notecraft.cloud/"
        got_locs = []
        for entry in entries:
            loc = entry.findtext("s:loc", "", ns); got_locs.append(loc)
            alts = {a.get("hreflang"): a.get("href") for a in entry.findall("x:link", ns)}
            if alts != want_alts:
                errors.append(f"sitemap alternates for {loc}")
        if got_locs != want_locs:
            errors.append(f"sitemap locations: {got_locs}")
    # The committed pages must be exactly what the generator produces from the
    # English master and page-strings.json (no hand edits, no missing strings).
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
    import localize_pages
    try:
        if localize_pages.main(["--check"]) != 0:
            errors.append("locale pages are out of date with localize_pages.py")
    except ValueError as e:
        errors.append(f"localize_pages: {e}")
    # The demo's loading screen: every language has every message.
    shell = (pathlib.Path(__file__).resolve().parent / "demo-shell-i18n.js").read_text(encoding="utf-8")
    texts = json.loads(shell.split("/* texts */")[1].split("/* end texts */")[0])
    if sorted(texts) != sorted(CODES):
        errors.append(f"demo shell languages: {sorted(texts)}")
    for code, messages in texts.items():
        if set(messages) != set(texts["en"]) or not all(messages.values()):
            errors.append(f"{code}: demo shell messages are incomplete")
    if errors:
        print("\n".join(errors)); return 1
    print(f"localized pages ok: {len(CODES)} codes")
    return 0
if __name__ == "__main__":
    sys.exit(main())
