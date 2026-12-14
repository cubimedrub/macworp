#!/bin/sh
# Installs /keys/id_ed25519.pub as the authorized key of the `ansible` user, then runs the command.
set -eu
install -d -m 700 -o ansible -g ansible /home/ansible/.ssh
install -m 600 -o ansible -g ansible /keys/id_ed25519.pub /home/ansible/.ssh/authorized_keys
exec "$@"
