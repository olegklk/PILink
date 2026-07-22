## Notes

**PI Link** — on-device Russian streaming speech-to-text for the Anbernic RG35XX Pro (ROCKNIX).

Uses [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) Zipformer transducer models running fully on-device (no cloud):
- **int8** (streaming) — `sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16` (~25 MB encoder)

Text is recognized in real time as you speak (streaming). The previous recognized text is NOT erased when starting a new recording — new text is appended. Clear explicitly with Y / Backspace.

Thanks to the [k2-fsa / sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) team for the ONNX speech recognition runtime and pretrained Russian Zipformer models.

## Requirements

- ROCKNIX on Anbernic RG35XX Pro (Allwinner H700, aarch64).
- sherpa-onnx static build installed at `/storage/sherpa-onnx/sherpa-onnx-v1.10.45-linux-aarch64-static/`.
- Russian streaming int8 model unpacked at `/storage/sherpa-onnx/sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16/`.
- A USB microphone connected (appears as ALSA `plughw:1,0`). The built-in H616 codec has playback only.

## Controls

| Button | Action |
|----|--------|
| A / Enter | Start / stop streaming |
| D-Pad Up/Down / L2 / R2 | Scroll text |
| Y / Backspace | Clear text |
| X | Clear text (alias) |
| B / Start | Exit |

## How it works

The app spawns a local `sherpa-onnx-online-websocket-server` with the int8 streaming model, then streams raw PCM (16 kHz, mono, int16) from `arecord -D plughw:1,0` to the server over a WebSocket. The server returns partial (yellow) and final (white) text segments in real time.

First launch takes ~40–45 s (onnxruntime + model load from SD). After that, recognition is real time (RTF ≈ 0.2–0.3).
