#!/bin/sh
# Adds the Send to NoteCraft printer to CUPS (issue #818). Run as root, by the deb and rpm
# packages after they install, or by NoteCraft's Options through pkexec. The printer is local to
# this computer and not shared.
notice_failure() {
    echo "$1" >&2
    # Printer setup is optional during packaging, but Options must report failure.
    if [ "${NOTECRAFT_PACKAGE_HOOK:-0}" = 1 ]; then
        exit 0
    fi
    exit 1
}
command -v lpadmin >/dev/null 2>&1 || notice_failure "CUPS is not installed: install CUPS before adding Send to NoteCraft."
lpadmin -p Send_to_NoteCraft -E -v notecraft:/ -P /usr/share/notecraft/cups/send-to-notecraft.ppd \
    -D "Send to NoteCraft" -L "This computer" -o printer-is-shared=false ||
    notice_failure "Could not add Send to NoteCraft. Check that the CUPS scheduler is running."
# Start NoteCraft when a print arrives, for each person, from their next sign-in.
if command -v systemctl >/dev/null 2>&1; then
    systemctl --global enable notecraft-print.path >/dev/null 2>&1 || true
fi
