# Quickstart

## Desktop app

1. Install a container runtime: Podman (recommended) or Docker (Docker Desktop on macOS and Windows).
2. Download the installer for your system from the [releases](https://github.com/cubimedrub/macworp/releases) and install it as described in [Installing the desktop app](install.md). The installers are not code signed, so Windows and macOS warn on first start; the page explains how to continue.
3. Start MAcWorP. The first start runs a self check (the *doctor*). Fix everything it marks as a warning; the engine images are pulled on first use.
4. Create a **project**: it is the folder for your data and results.
5. Create a **workflow** (or install one from the workflow hub): choose the engine and the source (local files, a Git repository or an nf-core pipeline) and the parameters the user may edit.
6. Open the project, choose the workflow, fill in the parameters and press **Start**. The log and the progress update while it runs; results appear in the project folder with previews.

## Web deployment

The web deployment consists of the backend, the web frontend and one or more workers. Container images for all three are published with each release (see [Server components](install.md#server-components)). The Ansible playbooks in [Deploying a server with Ansible](deployment.md) install all of it.

## Next steps

* Make your own workflow usable: [Integrating workflows](workflow_integration.md).
* Understand the file types MAcWorP reads and writes: [File formats](file-formats.md).
