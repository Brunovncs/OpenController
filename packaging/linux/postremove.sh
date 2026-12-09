#!/bin/sh
# After the .deb or .rpm is removed: udev stops applying the rule. A rule OpenController wrote to
# /etc for its user stays; the uninstall in the tarball, or deleting it by hand, removes it.
if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules 2>/dev/null || true
fi
exit 0
