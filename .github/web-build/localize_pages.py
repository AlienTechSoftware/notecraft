"""Build the static locale pages (website/<code>/index.html) from the English page.

The English page (website/en/index.html) is the master. Every locale page is
generated from it by replacing:

  * the text of each data-i18n element, from page-strings.json;
  * the title, description and social meta tags;
  * the alt text of the images that carry text;
  * the language attributes, canonical and og:url, and the picker state.

There is no silent English fallback: every code must provide every key, and
a missing key fails the build. Run with --check to verify that the committed
pages match the generator output (used by the test suite), or without
arguments to write them.
"""
import html
import json
import pathlib
import re
import sys

CODES = "en ar de es fa fi fr he hi hu it ja ka ko nl pl pt-BR ru sv tr uk ur zh".split()
RTL = {"ar", "fa", "he", "ur"}
ROOT = pathlib.Path(__file__).resolve().parents[2]
SITE = ROOT / ("website" if (ROOT / "website").is_dir() else "site")
STRINGS = pathlib.Path(__file__).resolve().parent / "page-strings.json"

# English alt text in the master page, and the key that translates it.
ALT_KEYS = {
    "NoteCraft koala logo": "altLogo",
    "Testing needed": "altTesting",
    "A koala crafting a collage of nature drawings": "altCrafting",
}
CELEBRATION_ALT_PREFIX = 'alt="NoteCraft celebration banner'
# Head and social tags: (regex prefix, English key-independent target).
META_KEYS = {
    'title': "pageTitle",
    'meta name="description"': "pageDescription",
    'meta property="og:title"': "pageTitle",
    'meta property="og:description"': "pageDescription",
    'meta name="twitter:title"': "pageTitle",
    'meta name="twitter:description"': "pageDescription",
}
BADGES = {"pt-BR": "PT"}
DATA_I18N = re.compile(
    r'(<([a-zA-Z0-9]+)\b[^>]*\bdata-i18n="(\w+)"[^>]*>)(.*?)(</\2>)', re.DOTALL)


def load_strings():
    data = json.loads(STRINGS.read_text(encoding="utf-8"))
    return {k: v for k, v in data.items() if not k.startswith("_")}


def required_keys(master):
    keys = set(m.group(3) for m in DATA_I18N.finditer(master))
    keys |= {"automatic", "languageLabel", "chooseTheme", "pageTitle", "pageDescription"}
    keys |= set(ALT_KEYS.values()) | {"altCelebration"}
    return keys


def render(master, code, strings):
    s = strings[code]
    rtl = code in RTL
    out = master

    def sub_once(pattern, repl, text, count=1):
        new, n = re.subn(pattern, repl, text, flags=re.DOTALL)
        if n != count:
            raise ValueError(f"{code}: expected {count} match(es) for {pattern!r}, got {n}")
        return new

    def lit(old, new, text):
        if text.count(old) != 1:
            raise ValueError(f"{code}: expected one {old!r}, found {text.count(old)}")
        return text.replace(old, new)

    # Language attributes, canonical, og:url.
    out = lit('<html lang="en" dir="ltr">',
              f'<html lang="{code}" dir="{"rtl" if rtl else "ltr"}">', out)
    out = lit('<meta property="og:url" content="https://notecraft.cloud/en/">',
              f'<meta property="og:url" content="https://notecraft.cloud/{code}/">', out)
    out = lit('<link rel="canonical" href="https://notecraft.cloud/en/">',
              f'<link rel="canonical" href="https://notecraft.cloud/{code}/">', out)

    # Head text.
    for marker, key in META_KEYS.items():
        value = html.escape(s[key], quote=True)
        if marker == "title":
            out = sub_once(r"<title>.*?</title>", f"<title>{value}</title>", out)
        else:
            out = sub_once(rf"<{re.escape(marker)} content=\"[^\"]*\">",
                           f'<{marker} content="{value}">', out)

    # Images with text.
    for english, key in ALT_KEYS.items():
        out = lit(f'alt="{english}"', f'alt="{html.escape(s[key], quote=True)}"', out)
    out = sub_once(r'alt="NoteCraft celebration banner[^"]*"',
                   f'alt="{html.escape(s["altCelebration"], quote=True)}"', out)

    # Labels.
    out = lit('<nav class="language-menu" aria-label="Language">',
              f'<nav class="language-menu" aria-label="{html.escape(s["languageLabel"])}">', out)
    out = lit('aria-label="Choose a theme"',
              f'aria-label="{html.escape(s["chooseTheme"], quote=True)}"', out)
    out = lit('Automatic: <span data-auto-language>',
              f'{html.escape(s["automatic"])} <span data-auto-language>', out)

    # Picker: the summary label, badge and current-language mark.
    badge = BADGES.get(code, code.upper())
    out = lit('<summary aria-label="Language: en">',
              f'<summary aria-label="{html.escape(s["languageLabel"])}: {code}">', out)
    out = lit('<span>EN</span></summary>', f'<span>{badge}</span></summary>', out)
    out = lit('<a href="../en/" lang="en" hreflang="en" aria-current="true">',
              '<a href="../en/" lang="en" hreflang="en">', out)
    out = lit(f'<a href="../{code}/" lang="{code}" hreflang="{code}">',
              f'<a href="../{code}/" lang="{code}" hreflang="{code}" aria-current="true">', out)

    # Visible text, from the translation for each data-i18n key.
    def replace_text(match):
        key = match.group(3)
        return match.group(1) + s[key] + match.group(5)

    out = DATA_I18N.sub(replace_text, out)
    return out


def build(strings, master):
    need = required_keys(master)
    pages = {}
    for code in CODES:
        if code == "en":
            continue
        if code not in strings:
            raise ValueError(f"page-strings.json has no entry for {code}")
        missing = sorted(need - set(strings[code]))
        if missing:
            raise ValueError(f"{code}: missing strings {missing}")
        extra = sorted(set(strings[code]) - need)
        if extra:
            raise ValueError(f"{code}: unused strings {extra}")
        pages[code] = render(master, code, strings)
    return pages


def main(argv):
    check = "--check" in argv
    master_path = SITE / "en" / "index.html"
    master = master_path.read_text(encoding="utf-8")
    pages = build(load_strings(), master)
    bad = []
    for code, text in pages.items():
        target = SITE / code / "index.html"
        if check:
            if not target.is_file() or target.read_text(encoding="utf-8") != text:
                bad.append(str(target))
        else:
            target.write_text(text, encoding="utf-8", newline="\n")
    if bad:
        print("out of date, run localize_pages.py:\n" + "\n".join(bad))
        return 1
    print(("pages match" if check else "pages written") + f": {len(pages)} locales")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
