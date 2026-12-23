(function () {
  var theme = "system";
  var lang = "";
  try {
    theme = localStorage.getItem("laminar.theme") || "system";
    lang = localStorage.getItem("laminar.lang") || "";
  } catch (e) {}
  if (theme !== "dark" && theme !== "light") {
    theme = window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }
  var root = document.documentElement;
  root.setAttribute("data-theme", theme);
  if (!lang) lang = (navigator.language || "en").toLowerCase().indexOf("ru") === 0 ? "ru" : "en";
  root.setAttribute("lang", lang);
  if (/Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent)) root.setAttribute("data-os", "macos");
})();
