#!/bin/sh
# Adds the Send to NoteCraft printer to CUPS (issue #818). Run as root, by the deb and rpm
# packages after they install, or by NoteCraft's Options through pkexec. The printer is local to
# this computer and not shared.
set -e
command -v lpadmin >/dev/null 2>&1 || { echo "CUPS is not installed: no Send to NoteCraft printer" >&2; exit 0; }
lpadmin -p Send_to_NoteCraft -E -v notecraft:/ -P /usr/share/notecraft/cups/send-to-notecraft.ppd \
    -D "Send to NoteCraft" -L "This computer" -o printer-is-shared=false
# Start NoteCraft when a print arrives, for each person, from their next sign-in.
if command -v systemctl >/dev/null 2>&1; then
    systemctl --global enable notecraft-print.path >/dev/null 2>&1 || true
fi
