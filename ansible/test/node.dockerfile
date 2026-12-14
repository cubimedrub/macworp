# A "host" for testing the playbooks: Ubuntu 24.04 with systemd and sshd, like a fresh server.
# Run it privileged (the playbooks install Docker inside), see docker-compose.yml.
FROM ubuntu:24.04

ENV container=docker DEBIAN_FRONTEND=noninteractive

RUN apt-get update \
    && apt-get install -y --no-install-recommends systemd systemd-sysv dbus openssh-server sudo \
        python3 python3-apt ca-certificates curl iproute2 iptables kmod \
    && rm -rf /var/lib/apt/lists/* \
    # the user Ansible connects as
    && useradd -m -s /bin/bash ansible \
    && echo 'ansible ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/ansible \
    && mkdir -p /run/sshd /home/ansible/.ssh \
    && systemctl enable ssh \
    # units that cannot work in a container
    && systemctl mask getty.target systemd-udevd.service systemd-udev-trigger.service \
        systemd-journald-audit.socket systemd-networkd-wait-online.service

# Docker is installed by the playbooks. Inside a container its containerd snapshotter cannot create
# whiteout files, so use the classic overlay2 driver (the playbooks leave daemon.json alone).
RUN mkdir -p /etc/docker \
    && echo '{"storage-driver": "overlay2", "features": {"containerd-snapshotter": false}}' > /etc/docker/daemon.json

# Installs the public key of the controller, then hands over to systemd
COPY node-entrypoint.sh /usr/local/bin/node-entrypoint
RUN chmod +x /usr/local/bin/node-entrypoint

STOPSIGNAL SIGRTMIN+3
ENTRYPOINT ["/usr/local/bin/node-entrypoint"]
CMD ["/sbin/init"]
