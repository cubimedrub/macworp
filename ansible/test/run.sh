#!/usr/bin/env bash
# Tests the Ansible playbooks on two throw-away Ubuntu hosts in Docker (needs Docker with
# Compose; the first run builds the images from this checkout and takes a while).
#
#   ./run.sh           build images, start the hosts, run web.yml and worker.yml, check the result
#   ./run.sh rebuild   as above, but rebuild the images first
#   ./run.sh shell     open a shell in the controller (ansible-playbook -i test/inventory.yml ...)
#   ./run.sh down      remove the hosts and their volumes
#
# The site is then at http://localhost:8080 (send the header `Host: macworp.test`).
set -euo pipefail
cd "$(dirname "$0")"
root="$(cd ../.. && pwd)"
compose=(docker compose -f docker-compose.yml)
command="${1:-up}"

case "$command" in
  down)
    "${compose[@]}" --profile tools down -v
    exit 0
    ;;
  shell)
    exec "${compose[@]}" run --rm controller bash
    ;;
  up | rebuild) ;;
  *)
    echo "usage: $0 [up|rebuild|shell|down]" >&2
    exit 2
    ;;
esac

mkdir -p .keys artifacts
[ -f .keys/id_ed25519 ] || ssh-keygen -q -t ed25519 -N '' -C macworp-ansible-test -f .keys/id_ed25519

# Local images and the worker binary: the playbooks load/copy them instead of pulling a release
for name in backend web worker; do
  if [ "$command" = rebuild ] || ! docker image inspect "macworp-$name:test" >/dev/null 2>&1; then
    echo "== building macworp-$name:test"
    docker build -f "$root/docker/$name.dockerfile" -t "macworp-$name:test" "$root"
  fi
done
docker save -o artifacts/backend.tar macworp-backend:test
docker save -o artifacts/web.tar macworp-web:test
container="$(docker create macworp-worker:test)"
docker cp "$container:/usr/bin/macworp_worker" artifacts/macworp_worker
docker rm "$container" >/dev/null

echo "== starting the hosts"
"${compose[@]}" up -d --build server worker
for host in server worker; do
  until "${compose[@]}" exec -T "$host" systemctl is-system-running --wait 2>/dev/null | grep -qE 'running|degraded'; do
    sleep 2
  done
done

play() {
  "${compose[@]}" run --rm controller ansible-playbook -i test/inventory.yml "$@"
}
echo "== web.yml"
play web.yml
echo "== worker.yml"
play worker.yml

echo "== checking"
site=(curl -fsS -H 'Host: macworp.test')
fail=0
check() {
  local what="$1"
  shift
  if "$@" >/dev/null 2>&1; then echo "ok    $what"; else echo "FAIL  $what"; fail=1; fi
}
check "API answers below /api" "${site[@]}" http://localhost:8080/api/utilities/healthcheck
check "frontend served" bash -c "curl -fsS -H 'Host: macworp.test' http://localhost:8080/ | grep -q 'id=\"main\"'"
check "security headers" bash -c "curl -sI -H 'Host: macworp.test' http://localhost:8080/ | grep -qi '^x-content-type-options: nosniff'"
check "no HSTS in http mode" bash -c "! curl -sI -H 'Host: macworp.test' http://localhost:8080/ | grep -qi '^strict-transport-security'"
check "worker service active" "${compose[@]}" exec -T worker systemctl is-active --quiet macworp-worker
# Log in as a throw-away admin and ask the backend how many workers announced themselves
"${compose[@]}" exec -T server sh -c 'echo testpass-1234 > /tmp/pw && docker run --rm --network macworp \
  -v /opt/macworp/backend/config:/config:ro -v /tmp/pw:/pw:ro macworp-backend:test \
  user create -c /config/config.toml --is-admin --password-file /pw tester Test User test@example.org' >/dev/null 2>&1 || true
workers_online() {
  local jwt
  jwt="$(curl -fsS -H 'Host: macworp.test' -H 'content-type: application/json' \
    -d '{"username":"tester","password":"testpass-1234"}' http://localhost:8080/api/login/with-local)"
  curl -fsS -H 'Host: macworp.test' -H "Authorization: JWT $jwt" http://localhost:8080/api/utilities/engines \
    | grep -q '"workers_online":[1-9]'
}
check "worker announced itself to the backend" workers_online
exit "$fail"
