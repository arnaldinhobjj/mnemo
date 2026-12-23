#!/usr/bin/env bash
# Drive the Mnemo app in a headless Linux container: start it under Xvfb with software
# Vulkan, click, type, ask the chat a question, and take screenshots or frame sequences.
#
#   source scripts/headless.sh
#   mnemo_start                      # builds, starts Xvfb :99 and the app, waits for its window
#   mnemo_ask "How does the engine work?" 12   # types into the composer, sends, waits 12 s
#   mnemo_chats                      # show or hide the list of past chats
#   mnemo_go map                     # any place in the sidebar (learn, review, cards, palace, 3d, map, projects, chats, files, you)
#   mnemo_3d                         # put the 3D model on the board
#   mnemo_cards                      # show or hide the memory cards panel
#   mnemo_palace                     # show the memory palace on the board
#   mnemo_shot out/chat.png          # whole screen (1440x860)
#   mnemo_shot out/card.png 420x340+0+400      # a crop: WIDTHxHEIGHT+X+Y
#   mnemo_frames out/anim 6 0.5 420x340+0+400  # 6 crops 0.5 s apart + out/anim_sheet.png
#   mnemo_click 200 411              # left click at x, y
#   mnemo_scroll up 3                # up explodes the model, down pulls it back together
#   mnemo_stop
#
# Needs: Xvfb, xdotool, ImageMagick (import, montage), mesa lavapipe
# (/usr/share/vulkan/icd.d/lvp_icd.json). Screen coordinates are for a 1440x860 screen.
#
# The app opens on Mnemo's question across the board, with the composer in the middle; once
# a chat has a message, the conversation sits in a 400 px panel at the right. MNEMO_LAYOUT
# (home or lesson) tracks which, so the helpers click the right places: mnemo_ask moves it
# on to lesson and mnemo_new_chat back to home. The sidebar at the left never moves.

: "${MNEMO_ROOT:=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
: "${MNEMO_DISPLAY:=:99}"
: "${MNEMO_SCREEN:=1440x860x24}"
: "${MNEMO_LOG:=${TMPDIR:-/tmp}/mnemo-app.log}"

_mnemo_env() {
  export DISPLAY="$MNEMO_DISPLAY" WINIT_UNIX_BACKEND=x11 \
    VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
}

# Build and start the app (extra arguments go to mnemo-app, e.g. --projects-dir DIR).
mnemo_start() {
  _mnemo_env
  (cd "$MNEMO_ROOT" && cargo build -q -p mnemo-app) || return 1
  if ! xdotool getdisplaygeometry >/dev/null 2>&1; then
    (Xvfb "$MNEMO_DISPLAY" -screen 0 "$MNEMO_SCREEN" >/dev/null 2>&1 &)
    sleep 1
  fi
  mnemo_stop 2>/dev/null || true
  (nohup "$MNEMO_ROOT/target/debug/mnemo-app" "$@" >"$MNEMO_LOG" 2>&1 &)
  MNEMO_LAYOUT=home
  for _ in $(seq 1 60); do
    if [ -n "$(mnemo_window)" ]; then sleep 2; echo "mnemo window $(mnemo_window)"; return 0; fi
    sleep 0.5
  done
  echo "mnemo-app did not open a window; log: $MNEMO_LOG" >&2
  tail -20 "$MNEMO_LOG" >&2
  return 1
}

mnemo_window() { _mnemo_env; xdotool search --name Mnemo 2>/dev/null | head -1; }

mnemo_stop() { pkill -f target/debug/mnemo-app || true; }

mnemo_click() { _mnemo_env; xdotool mousemove "$1" "$2" click 1; sleep "${3:-0.5}"; }

# Type text into whatever has focus (the window gets keyboard focus first).
mnemo_type() {
  _mnemo_env
  xdotool windowfocus --sync "$(mnemo_window)"
  xdotool type --delay 20 "$1"
}

mnemo_key() { _mnemo_env; xdotool windowfocus --sync "$(mnemo_window)"; xdotool key "$@"; }

mnemo_scroll() {
  _mnemo_env
  local button=4; [ "$1" = down ] && button=5
  xdotool mousemove "${3:-770}" "${4:-300}"
  for _ in $(seq 1 "${2:-1}"); do xdotool click "$button"; sleep 0.1; done
}

# Where things are: the sidebar's places, and the composer in the current layout.
_mnemo_at() {
  case $1 in
    learn) echo "106 78" ;; review) echo "106 116" ;; cards) echo "106 154" ;;
    palace) echo "106 192" ;; 3d) echo "106 230" ;; map) echo "106 268" ;;
    projects) echo "106 711" ;; chats) echo "106 749" ;; files) echo "106 787" ;; you) echo "106 825" ;;
    new) echo "1412 23" ;;
    composer) if [ "${MNEMO_LAYOUT:-home}" = home ]; then echo "740 255"; else echo "1240 748"; fi ;;
  esac
}

# Open one of the sidebar's places: learn, review, cards, palace, 3d, map, projects, chats, files, you.
mnemo_go() {
  # shellcheck disable=SC2046
  mnemo_click $(_mnemo_at "$1") "${2:-1}"
}

# Ask a question and wait for the streamed reply (default 12 s).
mnemo_ask() {
  mnemo_go composer 0.2
  mnemo_type "$1"
  mnemo_key Return
  MNEMO_LAYOUT=lesson
  sleep "${2:-12}"
}

# Start a new lesson (the + at the top of the conversation).
mnemo_new_chat() { mnemo_go new; MNEMO_LAYOUT=home; }

mnemo_chats() { mnemo_go chats; }
mnemo_cards() { mnemo_go cards; }
mnemo_palace() { mnemo_go palace 3; }
mnemo_3d() { mnemo_go 3d 2; }

# Screenshot of the whole screen, or of a crop WIDTHxHEIGHT+X+Y.
mnemo_shot() {
  _mnemo_env
  mkdir -p "$(dirname "$1")"
  if [ -n "$2" ]; then import -window root -crop "$2" +repage "$1"; else import -window root "$1"; fi
}

# N screenshots INTERVAL seconds apart (optionally cropped), plus PREFIX_sheet.png.
# Software rendering is slow, so animations advance less than real time between frames.
mnemo_frames() {
  local prefix=$1 n=${2:-6} interval=${3:-0.5} crop=$4 files=()
  for i in $(seq 1 "$n"); do
    mnemo_shot "${prefix}_$i.png" "$crop"
    files+=("${prefix}_$i.png")
    sleep "$interval"
  done
  montage "${files[@]}" -tile 3x -geometry +4+4 "${prefix}_sheet.png"
  echo "${prefix}_sheet.png"
}
