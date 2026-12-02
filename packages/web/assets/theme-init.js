// Applies the stored colour theme before the first paint, so a light-theme user does not see a
// dark flash while the app loads. Load it in <head>, synchronously. Dark is the default.
// The key must match `THEME_KEY` of the app's storage (MAcWorP: "theme").
(function () {
  var theme = "dark";
  try {
    var stored = window.localStorage.getItem("theme");
    if (stored === "light" || stored === "dark") theme = stored;
  } catch (_) {}
  document.documentElement.setAttribute("data-bs-theme", theme);
})();
