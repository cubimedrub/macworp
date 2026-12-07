# Changelog

Release notes per version. The release workflow copies the section named after the version in
`Cargo.toml` (`## 0.1.0`) into the GitHub release. A release candidate (`v0.1.0-rc1`) uses the
section of the version it precedes.

## 0.1.0

First packaged release: desktop installers (Windows per-user installer, macOS arm64 disk image,
Linux AppImage), standalone worker binary and backend, web and worker container images. Installers
are not code signed, see `docs/install.md`.

Linux desktop: the AppImage bundles WebKitGTK that also works on distributions other than the
building one, and has working title bar buttons and window dragging on Qt and GTK desktops.

### Known limits

Not tried by hand yet:

- System sleep on real hardware (suspend, unplug, lid) on Windows and Linux; a run log gets no note
  after a suspend.
- The VM memory dialog in the running app (Podman machine on Mac, Docker Desktop on Mac and Windows,
  Hyper-V); there is no CPU setting.
- Windows WebView2 bootstrapper on a machine without WebView2, and the SmartScreen warning text.
- A workflow run on Windows ARM.
- GNOME, COSMIC and x86_64 Linux desktops not tested

CI does not yet run engines on macOS and Windows, has no Snakemake or CWL end-to-end test and no
Postgres-backed tests.
