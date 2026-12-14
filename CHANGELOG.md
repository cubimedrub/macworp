# Changelog

Release notes per version. The release workflow copies the section named after the version in
`Cargo.toml` (`## 0.1.0`) into the GitHub release. A release candidate (`v0.1.0-rc1`) uses the
section of the version it precedes.

## 0.1.0

First packaged release: desktop installers (Windows per-user installer and portable zip, macOS arm64
disk image, Linux AppImage), standalone worker binary and backend, web and worker container images. Installers
are not code signed, see `docs/install.md`.

### Ansible deployment

`ansible/` installs a server on Debian or Ubuntu: backend, web frontend and Caddy as containers
(PostgreSQL optional), workers as native systemd services with rootless Podman, optional NFS
storage. Caddy serves one domain over HTTP only, HTTPS with your certificate or automatic HTTPS,
with secure headers. Images can be the latest release, another name, or a local tarball. See
`docs/deployment.md`.

- **API prefix:** the backend now serves every route below `/api` (`core::routing::API_PREFIX`),
  so frontend pages and API routes can share one domain. **Breaking:** reverse proxies in front of
  the backend must forward `/api/*`; worker `--backend-url` and `MACWORP_BASE_URL` stay the plain
  address (the clients add `/api`). The `macworp_backend` image
  has an entrypoint (`serve /config/config.toml`), a new `hash-password` command, and releases push
  a `latest` image tag.
- **Web image:** the Caddyfile no longer sends `Access-Control-Allow-Origin: *`.

### AI help for failed runs

A failed run now has two buttons, "Explain for users" and "Explain for experts". They ask a large
language model (LLM) why the run failed and show the answer as formatted text while it arrives.
The help is off until it is set up and never runs by itself.

- **User answer:** plain words for people who know nothing about containers or workflow engines:
  what happened, who can fix it (you, the workflow author or the administrator) and what to do
  next. It follows the deployment: on a server it never asks for a terminal command and sends
  installation problems to the administrator; on the Windows desktop it only points to Docker
  Desktop, Podman Desktop and MAcWorP's settings; on macOS it describes the graphical apps first;
  on Linux it gives terminal commands.
- **Expert answer:** the log lines that show the cause, the level that failed (tool, engine
  container, container runtime, host) and what to check, with console and graphical routes on the
  desktop.
- **What is sent:** the end of the run log (default 32 KiB, `max_log_bytes`) and a few facts: status,
  exit code, engine and version, container runtime, where it ran and the user's role. Secrets,
  e-mail addresses and user names in home directories are masked first. This is best effort: host
  names and project data stay, so a self-hosted provider is the safer choice for sensitive runs.
  The panel says where the log goes before anything is sent.
- **Providers:** OpenAI, Anthropic, Gemini, Mistral, OpenRouter and GitHub Models (hosted), and
  Ollama or any OpenAI-compatible server (self-hosted).
- **Web and standalone:** the administrator sets a global provider in the `[llm]` table of the
  configuration. With `allow_user_llms = true` every user may also set up an LLM of their own,
  whether or not a global provider exists: a key for a hosted provider or the address of their own
  server. The button "Use my own LLM" is in the user menu of the sidebar and under a failed run.
  Keys are encrypted in the database (libsodium XChaCha20-Poly1305, with the new `key_secret` of
  the configuration, at least 32 bytes), never shown again and only the last four characters are
  displayed. Each user may ask a limited number of times per hour (`requests_per_hour_per_user`,
  default 20). **Run `db-migrate`**: a new table holds the keys and a column the server address.
- **Bring your own model (web):** users may name their own Ollama, llama.cpp or other
  OpenAI-compatible server by address (key optional). The backend connects to it, so it must be
  reachable from the server. `blocked_networks` (CIDR list) keeps the backend away from networks
  it must not probe; it is checked when the address is saved and on every connection (also after
  a name changes its address), redirects and proxies are not used, and an address with a user name
  or password is refused. The default list blocks the backend's own host (loopback) and the
  link-local range with the cloud metadata service; private networks stay reachable. Setting the
  list replaces the default, so list everything to block, such as the internal networks of the
  installation. The administrator's own provider is not checked.
- **Desktop:** the Settings page manages a list of providers (add, test connection, choose, remove).
  Keys go to the system keychain (macOS Keychain, Windows Credential Manager, Linux Secret
  Service); without a secret service on Linux they are kept in a private file (`llm-keys.toml`,
  mode 0600) in the app's data directory.

### Known limits

Not tried by hand yet:

- The hosted providers (OpenAI, Anthropic, Gemini, Mistral, OpenRouter, GitHub Models) with real
  keys; the tests and manual checks used a local OpenAI-compatible server.
- A real Ollama or llama.cpp server entered as a user's own model (only a fake server in tests).
- The AI answers are written by a model and can be wrong; the quality of the new prompts was
  checked on few failures only.

- System sleep on real hardware (suspend, unplug, lid) on Windows and Linux; a run log gets no note
  after a suspend.
- The VM memory dialog in the running app (Podman machine on Mac, Docker Desktop on Mac and Windows,
  Hyper-V); there is no CPU setting.
- Windows WebView2 bootstrapper on a machine without WebView2, and the SmartScreen warning text.
- A workflow run on Windows ARM.
- GNOME, COSMIC and x86_64 Linux desktops not tested

CI does not yet run engines on macOS and Windows, has no Snakemake or CWL end-to-end test and no
Postgres-backed tests.
