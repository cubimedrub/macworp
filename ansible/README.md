# Ansible deployment

Playbooks for a MAcWorP server (backend, web frontend and Caddy as containers, native workers).
The guide is [docs/deployment.md](../docs/deployment.md); start with `inventory/template.yml`.

```bash
ansible-galaxy collection install -r requirements.yml
cp inventory/template.yml inventory/prod.yml   # fill in the placeholders
ansible-playbook -i inventory/prod.yml web.yml
ansible-playbook -i inventory/prod.yml worker.yml
```

Roles: `macworp_defaults` (shared variables), `common`, `docker`, `docker_image`, `postgresql`,
`nfs`, `macworp_backend`, `macworp_web`, `caddy`, `container_runtime`, `macworp_worker`.
Check changes with `ansible-lint` and `ansible-playbook --syntax-check`.

## Testing the playbooks

`test/run.sh` runs them against two throw-away Ubuntu hosts in Docker (systemd, sshd, Docker inside),
with a controller container, so nothing is installed on your machine except Docker with Compose. It
builds the backend, web and worker images from this checkout and feeds them to the playbooks as a
tarball and a local binary, then checks the site at `http://localhost:8080` (header `Host:
macworp.test`). The first run takes a while (three Rust builds).

```bash
test/run.sh           # build, start the hosts, run web.yml and worker.yml, check
test/run.sh rebuild   # the same after rebuilding the images
test/run.sh shell     # shell in the controller: ansible-playbook -i test/inventory.yml web.yml
test/run.sh down      # remove the hosts and volumes
```

It covers HTTP mode, the PostgreSQL container, the local image and binary options and a Docker
worker that announces itself to the backend through Caddy. It does not cover TLS, NFS, rootless
Podman, or a release download. A second run changes only what is inherently repeated: loading the
image tarballs and the migration container (the worker play changes nothing).
