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
