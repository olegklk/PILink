## Notes

On-device Russian speech-to-text comparator for the Anbernic RG35XX Pro (ROCKNIX).

Uses [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) Zipformer transducer models running fully on-device (no cloud):
- **int8** — `sherpa-onnx-zipformer-ru-int8-2025-04-20` (encoder 67.6 MB)
- **small** — `sherpa-onnx-small-zipformer-ru-2024-09-18` int8 (encoder 23.9 MB)

Two stacked panels each record 5 seconds from the USB microphone and run offline recognition, showing the recognized text in a scrollable field along with inference time and RTF — so you can visually compare quality and speed of the two models by saying the same phrase into each.

Thanks to the [k2-fsa / sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) team for the ONNX speech recognition runtime and pretrained Russian Zipformer models.

## Requirements

- ROCKNIX on Anbernic RG35XX Pro (Allwinner H700, aarch64).
- sherpa-onnx static build installed at `/storage/sherpa-onnx/sherpa-onnx-v1.10.45-linux-aarch64-static/`.
- Russian models unpacked at `/storage/sherpa-onnx/sherpa-onnx-zipformer-ru-int8-2025-04-20/` and `/storage/sherpa-onnx/sherpa-onnx-small-zipformer-ru-2024-09-18/`.
- silero VAD at `/storage/sherpa-onnx/silero_vad.onnx` (not used by this app yet, but part of the standard install).
- A USB microphone connected (appears as ALSA `plughw:1,0`). The built-in H616 codec has playback only.

## Controls

| Button | Action |
|----|
| A | Record 5 s on focused panel + recognize |
| D-Pad Up/Down / L1 / R1 | Cycle focus between panels |
| Y | Clear focused panel |
| X | Clear all |
| B | Exit |
| Start | Exit |

## How it works

The app spawns `arecord -D plughw:1,0 -r 16000 -f S16_LE -c 1 -d 5 /tmp/stt_<panel>.wav` and then `sherpa-onnx-offline --tokens … --encoder … --decoder … --joiner … /tmp/stt_<panel>.wav`, parses the JSON `{ "text": … }` line and the `Elapsed seconds:` / `Real time factor (RTF):` lines from stderr. Each panel runs in its own background thread so the UI stays responsive.

First recognition after launch takes ~40–45 s (onnxruntime + model load from SD). Subsequent recognitions on the same process are real-time (RTF ≈ 0.2–0.3).
