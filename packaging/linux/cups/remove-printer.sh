#!/bin/sh
# Takes the Send to NoteCraft printer away (issue #818). Run as root before the package goes.
if command -v lpadmin >/dev/null 2>&1; then
    lpadmin -x Send_to_NoteCraft >/dev/null 2>&1 || true
fi
if command -v systemctl >/dev/null 2>&1; then
    systemctl --global disable notecraft-print.path >/dev/null 2>&1 || true
fi
exit 0
