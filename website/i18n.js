// Website languages: the same codes the app offers
// (en ar de es fa fi fr he hi hu it ja ka ko nl pl pt-BR ru sv tr uk ur zh).
// Static pages live at /<code>/; the picker links to them. Page text that has
// not had human review yet falls back to English rather than shipping
// unreviewed translations. Images stay in English.
(function () {
  var codes = ["en","ar","de","es","fa","fi","fr","he","hi","hu","it","ja","ka","ko","nl","pl","pt-BR","ru","sv","tr","uk","ur","zh"];
  var query = new URLSearchParams(location.search).get("lang");
  if (query && codes.indexOf(query) !== -1 && !location.pathname.startsWith("/" + query + "/")) {
    location.replace("/" + query + "/");
    return;
  }
  try {
    var lang = document.documentElement.lang;
    if (codes.indexOf(lang) !== -1) localStorage.setItem("notecraft-language", lang);
  } catch (e) {}
})();
