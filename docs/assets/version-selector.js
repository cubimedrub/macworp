// Version dropdown for the documentation site. The site is published as one build per version
// below a common root (`<root>/dev/`, `<root>/v1.2.3/`, `<root>/latest/`), and
// `<root>/versions.json` lists them as `[{"name": "dev", "path": "dev"}, ...]`. Without that file
// (local preview) nothing is added.
(function () {
  const toRoot = typeof path_to_root === "string" ? path_to_root : "";
  const pageUrl = new URL(window.location.href);
  const rootUrl = new URL(toRoot, pageUrl); // this version's root
  const sitesUrl = new URL("../", rootUrl); // the root of all versions
  const currentVersion = rootUrl.pathname.split("/").filter(Boolean).pop();
  const pagePath = pageUrl.pathname.slice(rootUrl.pathname.length);

  fetch(new URL("versions.json", sitesUrl))
    .then((response) => (response.ok ? response.json() : Promise.reject()))
    .then((versions) => {
      const select = document.createElement("select");
      select.id = "version-selector";
      select.title = "Documentation version";
      select.setAttribute("aria-label", "Documentation version");
      for (const version of versions) {
        const option = document.createElement("option");
        option.value = version.path;
        option.textContent = version.name;
        option.selected = version.path === currentVersion;
        select.appendChild(option);
      }
      select.addEventListener("change", () => {
        const base = new URL(select.value + "/", sitesUrl);
        const sameUrl = new URL(pagePath, base);
        // Open the same page when that version has it, else its start page
        fetch(sameUrl, { method: "HEAD" })
          .then((response) => (response.ok ? sameUrl : base))
          .catch(() => base)
          .then((target) => (window.location.href = target.href));
      });
      const buttons = document.querySelector(".right-buttons");
      if (buttons) buttons.prepend(select);
    })
    .catch(() => {});
})();
