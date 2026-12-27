#!/bin/bash
# In the machine, before Ferropost is installed: from now on no mail and no
# request to Let's Encrypt leaves it, not even after a restart.
set -e
cat > /root/guard.sh <<'G'
#!/bin/bash
out=$(ip route show default | awk '{print $5; exit}')
for chain in OUTPUT FORWARD; do
    iptables -t mangle -A "$chain" -o "$out" -p tcp -m multiport --dports 25,465,587 -j DROP
    iptables -t mangle -A "$chain" -o "$out" -m string --string letsencrypt --algo bm -j DROP
done
G
cat > /etc/systemd/system/guard.service <<'U'
[Unit]
Wants=network-online.target
After=network-online.target
Before=docker.service
[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/bin/bash /root/guard.sh
[Install]
WantedBy=multi-user.target
U
# Rocky Linux asks the machine's own DNS server, which loses answers under load.
if command -v nmcli > /dev/null; then
    nmcli con mod "System eth0" ipv4.ignore-auto-dns yes ipv4.dns "1.1.1.1 9.9.9.9"
    nmcli con up "System eth0" > /dev/null
fi
for _ in {1..60}; do getent hosts github.com > /dev/null && break; sleep 1; done
if command -v apt-get > /dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq git iptables > /dev/null 2>&1
else
    dnf install -y -q git iptables-nft > /dev/null 2>&1
fi
systemctl daemon-reload
systemctl enable -q --now guard
git init -q --bare -b main /root/origin.git
