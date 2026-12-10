#!/bin/sh
# Takes the Send to NoteCraft printer away (issue #818). Run as root.
# Debian passes an action and RPM passes the number of instances remaining after removal.
if [ "${NOTECRAFT_PACKAGE_HOOK:-0}" = 1 ]; then
    case "${1:-}" in
        upgrade|failed-upgrade|deconfigure) exit 0 ;;
        0|remove|purge|'') ;;
        *[!0-9]*) ;; # Arch Linux supplies a package version to pre_remove.
        *) exit 0 ;;
    esac
fi
status=0
if command -v lpadmin >/dev/null 2>&1; then
    lpadmin -x Send_to_NoteCraft || status=$?
else
    echo "CUPS is not installed: cannot remove Send to NoteCraft." >&2
    status=1
fi
if [ "$status" -ne 0 ] && [ "${NOTECRAFT_PACKAGE_HOOK:-0}" != 1 ]; then
    exit "$status"
fi
if command -v systemctl >/dev/null 2>&1; then
    systemctl --global disable notecraft-print.path >/dev/null 2>&1 || true
fi
exit 0
