#!/bin/bash
# PORTMASTER: sttcomparator.zip, STT FULL.sh

XDG_DATA_HOME=${XDG_DATA_HOME:-$HOME/.local/share}

if [ -d "/opt/system/Tools/PortMaster/" ]; then
  controlfolder="/opt/system/Tools/PortMaster"
elif [ -d "/opt/tools/PortMaster/" ]; then
  controlfolder="/opt/tools/PortMaster"
elif [ -d "$XDG_DATA_HOME/PortMaster/" ]; then
  controlfolder="$XDG_DATA_HOME/PortMaster"
else
  controlfolder="/roms/ports/PortMaster"
fi

source $controlfolder/control.txt
source $controlfolder/device_info.txt

[ -f "${controlfolder}/mod_${CFW_NAME}.txt" ] && source "${controlfolder}/mod_${CFW_NAME}.txt"
get_controls

GAMEDIR=/$directory/ports/sttcomparator

> "$GAMEDIR/log.txt" && exec > >(tee "$GAMEDIR/log.txt") 2>&1

cd "$GAMEDIR"

export SDL_GAMECONTROLLERCONFIG="$sdl_controllerconfig"

# gptokeyb reads the gamepad via evdev and injects keyboard keys our egui app reads.
$GPTOKEYB "stt-comparator.${DEVICE_ARCH}" -c "./sttcomparator.gptk" &

pm_platform_helper "$GAMEDIR/stt-comparator.${DEVICE_ARCH}" 2>/dev/null

# Ensure Wayland env is set for the egui app (ROCKNIX/Sway).
export WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-wayland-1}
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/var/run/0-runtime-dir}
export DISPLAY=${DISPLAY:-:0.0}
export SWAYSOCK=${SWAYSOCK:-$(ls /var/run/0-runtime-dir/sway-ipc.*.sock 2>/dev/null | head -1)}

# Launch the app (model = full) in the background, then focus + fullscreen its
# window via sway (ROCKNIX runs Sway/Wayland; the egui app opens a floating window
# and EmulationStation would otherwise keep keyboard focus).
./stt-comparator.${DEVICE_ARCH} full &
APPPID=$!
echo "[STT FULL] launched app PID=$APPPID"

SWAYSOCK=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock 2>/dev/null | head -1)
if [ -n "$SWAYSOCK" ] && command -v swaymsg >/dev/null 2>&1; then
  for attempt in 1 2 3 4 5; do
    sleep 0.6
    SWAYSOCK="$SWAYSOCK" swaymsg -t get_tree 2>/dev/null | grep -q '"STT FULL"' && break
  done
  SWAYSOCK="$SWAYSOCK" swaymsg '[title="STT FULL"] focus,fullscreen enable' 2>/dev/null
fi

# Wait for the app to exit (it does so on B/Esc via gptokeyb).
wait $APPPID

# Cleanup
$ESUDO kill -9 $(pidof gptokeyb) 2>/dev/null
$ESUDO systemctl restart oga_events 2>/dev/null &
printf "\033c" > /dev/tty0
