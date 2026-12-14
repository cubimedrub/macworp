# Installing the MAcWorP desktop app

Installers are attached to each [GitHub release](https://github.com/cubimedrub/macworp/releases) together with `SHA256SUMS`. Check the download with `sha256sum -c SHA256SUMS --ignore-missing` (Linux), `shasum -a 256 -c SHA256SUMS --ignore-missing` (macOS) or `Get-FileHash <file>` (Windows PowerShell, compare by eye).

## Prerequisites (all systems)

MAcWorP runs workflow engines inside containers, so it needs one container engine:

* **Podman** (recommended) or **Docker** on Linux.
* **Podman** (podman machine started) or **Docker Desktop** on macOS and Windows.

On first start the app runs a self check (the *doctor*) and lists the result in the status bar and on the Settings page: engine found, version, API socket reachable, memory of the container VM, folders shared with the VM. Fix anything marked as a warning or error before starting a workflow; the messages name the fix. The same check is available on the command line with `macworp_worker doctor`. Details: [container-runtimes.md](developers/container-runtimes.md).

## The installers are not code signed

Signing certificates are not affordable for this project, so Windows and macOS warn on first start. The files are built by the public release workflow (`.github/workflows/release.yml`) and can be checked against `SHA256SUMS`.

### Windows (`macworp-desktop-<version>-windows-x86_64.exe`, or `-windows-arm64.exe` on ARM PCs)

1. Run the installer. It installs **per user**, no administrator rights needed. The WebView2 runtime is installed with it when missing.
2. SmartScreen shows "Windows protected your PC": click **More info**, then **Run anyway**.
3. Start MAcWorP from the Start menu.

**Portable zip (no installer):** if antivirus or a company policy blocks the installer, download `macworp-desktop-<version>-windows-x86_64-portable.zip` (or `-windows-arm64-portable.zip`) instead. Unzip it into a local folder (not a network share), keep the `assets` folder next to the exe and start `macworp_desktop.exe`. No administrator rights are needed and nothing is installed. Antivirus may still flag the unsigned exe; add an exclusion for the folder you unzipped it to, which stays valid across releases. If the download is blocked, tick **Unblock** in the file's Properties before unzipping.

### macOS (`macworp-desktop-<version>-macos-arm64.dmg`, Apple silicon only)

1. Open the `.dmg` and drag MAcWorP to Applications.
2. The first start is blocked ("cannot be opened because the developer cannot be verified"). Either right-click the app, choose **Open**, then **Open** again, or run once:
   ```bash
   xattr -dr com.apple.quarantine /Applications/MAcWorP.app
   ```
3. Intel Macs are not covered by the release; build from source (see README).

### Linux (`macworp-desktop-<version>-linux-x86_64.AppImage`, or `-linux-arm64.AppImage` on ARM)

```bash
chmod +x macworp-desktop-*.AppImage
./macworp-desktop-*.AppImage
```

The AppImage needs the WebKitGTK 4.1 runtime from the distribution (Debian/Ubuntu: `sudo apt install libwebkit2gtk-4.1-0`; Fedora: `sudo dnf install webkit2gtk4.1`); it pulls in GTK 3, which the AppImage uses as well, so the window follows your desktop's theme and title bar. The window has its own title bar (a GTK header bar with minimise, maximise and close buttons) and no menu bar, and runs natively on Wayland and X11. Drag it by the empty part of the title bar; a double click maximizes or restores it. It follows the desktop's GTK theme (Breeze-GTK on KDE, Adwaita on GNOME). Checked by hand on 2026-12-01 with a local build (not yet the released AppImage): KDE Plasma on Wayland (Fedora 45 aarch64), LXQt and XFCE; GNOME, COSMIC and x86_64 are untested. On systems without FUSE 2 run it with `--appimage-extract-and-run`.

**SELinux (Fedora, RHEL):** Nextflow and CWL start their own task containers, which can only read project folders labelled `container_file_t`. A folder in your home directory is not, and the run then fails with a path error such as `Not a valid path value`. MAcWorP warns in the run log and names the fix; label the project folder once (only this folder changes, never switch SELinux off):

```bash
chcon -R -t container_file_t ~/Documents/my-project
```

## Server components

Each release also publishes, with the same version tag:

* container images `ghcr.io/cubimedrub/macworp-backend`, `macworp-web` and `macworp-worker`,
* the standalone worker binary `macworp-worker-<version>-linux-{x86_64,arm64}`.

Engine images (`macworp-nextflow`, `macworp-snakemake`, `macworp-cwl`) are published separately by the engine images workflow.

## Making a release (maintainers)

1. Set `[workspace.package] version` in `Cargo.toml`, add a `## <version>` section to `CHANGELOG.md`, merge to `dev`.
2. Dry run: start the **Release** workflow by hand (`workflow_dispatch`). It builds everything and keeps it as workflow artifacts; nothing is published.
3. Tag and push: `git tag v<version> && git push origin v<version>`. A suffix such as `v<version>-rc1` is published as a pre-release.
