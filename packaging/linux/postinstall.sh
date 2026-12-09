#!/bin/sh
# After the .deb or .rpm is installed or upgraded: the rule applies to the controllers already
# connected, and uinput is loaded now rather than at the next boot.
modprobe uinput 2>/dev/null || true
if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules 2>/dev/null || true
    udevadm trigger 2>/dev/null || true
fi
exit 0
