#!/bin/bash
# PORTMASTER: sttcomparator.zip, STT Comparator.sh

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

# Launch the app in the background, then focus + fullscreen its window via sway
# (ROCKNIX runs Sway/Wayland; the egui app opens a floating window and EmulationStation
# would otherwise keep keyboard focus, so gptokeyb-injected keys wouldn't reach us).
./stt-comparator.${DEVICE_ARCH} &
APPPID=$!

SWAYSOCK=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock 2>/dev/null | head -1)
if [ -n "$SWAYSOCK" ] && command -v swaymsg >/dev/null 2>&1; then
  for attempt in 1 2 3 4 5; do
    sleep 0.6
    SWAYSOCK="$SWAYSOCK" swaymsg -t get_tree 2>/dev/null | grep -q '"STT Comparator"' && break
  done
  SWAYSOCK="$SWAYSOCK" swaymsg '[title="STT Comparator"] focus,fullscreen enable' 2>/dev/null
fi

# Wait for the app to exit (it does so on B/Esc via gptokeyb).
wait $APPPID

# Cleanup
$ESUDO kill -9 $(pidof gptokeyb) 2>/dev/null
$ESUDO systemctl restart oga_events 2>/dev/null &
printf "\033c" > /dev/tty0
