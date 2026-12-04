#!/bin/bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$(dirname "$0")/.."
: "${WEBKIT_DISABLE_DMABUF_RENDERER:=1}"
: "${GDK_BACKEND:=x11}"
export WEBKIT_DISABLE_DMABUF_RENDERER GDK_BACKEND
if [ -n "${KALEM_WSLG_ENV:-}" ] && [ -f "$KALEM_WSLG_ENV" ]; then
  # shellcheck disable=SC1090
  source "$KALEM_WSLG_ENV"
fi

[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] || eval "$(dbus-launch --sh-syntax)"
if command -v fcitx5 >/dev/null; then
  : "${GTK_IM_MODULE:=fcitx}" "${XMODIFIERS:=@im=fcitx}" "${QT_IM_MODULE:=fcitx}"
  export GTK_IM_MODULE XMODIFIERS QT_IM_MODULE
  [ -f ~/.config/fcitx5/profile ] || install -D scripts/fcitx5/profile ~/.config/fcitx5/profile
  pgrep -x fcitx5 >/dev/null || fcitx5 -d --disable=wayland
else
  echo "fcitx5 not installed: skipping IME setup (CJK input is deferred anyway)" >&2
  unset GTK_IM_MODULE XMODIFIERS QT_IM_MODULE
fi

bun tauri dev
