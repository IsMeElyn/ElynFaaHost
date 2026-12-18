#!/usr/bin/env bash

if [[ ! -r /etc/os-release ]]; then
  eh_warn "Cannot identify distribution: /etc/os-release is unavailable."
else
  # shellcheck disable=SC1091
  source /etc/os-release
  eh_info "Distribution: ${PRETTY_NAME:-unknown} (${ID:-unknown})"
fi

machine="$(uname -m 2>/dev/null || printf unknown)"
case "$machine" in
  x86_64|aarch64|armv7l) eh_info "Architecture: $machine" ;;
  *) eh_warn "Architecture '$machine' has not been declared supported." ;;
esac

if command -v systemctl >/dev/null 2>&1 && [[ -d /run/systemd/system ]]; then
  eh_info "systemd: available"
else
  eh_warn "systemd: unavailable; service installation is not supported by this preview."
fi
