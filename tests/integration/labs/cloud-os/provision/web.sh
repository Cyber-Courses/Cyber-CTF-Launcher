#!/bin/sh
# A web server on whichever Linux the run put here: Apache from apt on Debian and Ubuntu, httpd
# from dnf or yum on Rocky, AlmaLinux and CentOS. The page names the OS it runs on.
set -eu
if command -v apt-get >/dev/null 2>&1; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq apache2
  service=apache2
else
  manager=$(command -v dnf || command -v yum)
  "$manager" install -y -q httpd
  service=httpd
fi
. /etc/os-release
echo "cloud-os: $ID $VERSION_ID" >/var/www/html/index.html
systemctl enable --now "$service"
systemctl restart "$service"
# The Red Hat family's firewall, when it runs, opens HTTP.
if command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
  firewall-cmd --permanent --add-service=http
  firewall-cmd --reload
fi
