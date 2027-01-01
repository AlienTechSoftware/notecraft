// Website languages: the same codes the app offers
// (en ar de es fa fi fr he hi hu it ja ka ko nl pl pt-BR ru sv tr uk ur zh).
// Static pages live at /<code>/; the picker is plain links to them, with
// "Automatic" first, like the app. Each locale page is generated from the
// English page by .github/web-build/localize_pages.py, which fails if any
// string is missing for a language. Translations are machine-made until
// native review (see .github/web-build/page-strings.json). Images stay in English.
(function () {
  var codes = ["en","ar","de","es","fa","fi","fr","he","hi","hu","it","ja","ka","ko","nl","pl","pt-BR","ru","sv","tr","uk","ur","zh"];
  var names = {"en":"English","ar":"العربية","de":"Deutsch","es":"Español","fa":"فارسی","fi":"Suomi","fr":"Français","he":"עברית","hi":"हिन्दी","hu":"Magyar","it":"Italiano","ja":"日本語","ka":"ქართული","ko":"한국어","nl":"Nederlands","pl":"Polski","pt-BR":"Português (Brasil)","ru":"Русский","sv":"Svenska","tr":"Türkçe","uk":"Українська","ur":"اردو","zh":"中文（简体）"};
  function automatic() {
    var wanted = navigator.languages || [navigator.language || "en"];
    for (var i = 0; i < wanted.length; i++) {
      var tag = String(wanted[i]).toLowerCase();
      if (tag === "pt" || tag.indexOf("pt-") === 0) return "pt-BR";
      var base = tag.split("-")[0];
      if (codes.indexOf(base) !== -1) return base;
    }
    return "en";
  }
  var query = new URLSearchParams(location.search).get("lang");
  if (query === "auto") {
    location.replace("/" + automatic() + "/" + location.hash);
    return;
  }
  if (query && codes.indexOf(query) !== -1 && !location.pathname.startsWith("/" + query + "/")) {
    location.replace("/" + codes[codes.indexOf(query)] + "/" + location.hash);
    return;
  }
  // Root page, no explicit language: restore the saved choice instead of
  // overwriting it with English. Explicit locale URLs stay authoritative.
  if (!query && (location.pathname === "/" || location.pathname === "/index.html")) {
    try {
      var saved = localStorage.getItem("notecraft-language");
      if (saved && saved !== "en" && codes.indexOf(saved) !== -1) {
        location.replace("/" + codes[codes.indexOf(saved)] + "/" + location.hash);
        return;
      }
    } catch (e) {}
  }
  var label = document.querySelector("[data-auto-language]");
  if (label) label.textContent = names[automatic()];
  // Close the picker on Escape or a click outside it.
  var picker = document.querySelector(".language-picker");
  if (picker) {
    document.addEventListener("click", function (event) {
      if (picker.open && !picker.contains(event.target)) picker.open = false;
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && picker.open) {
        picker.open = false;
        picker.querySelector("summary").focus();
      }
    });
  }
  try {
    var lang = document.documentElement.lang;
    if (codes.indexOf(lang) !== -1) localStorage.setItem("notecraft-language", lang);
  } catch (e) {}
})();
