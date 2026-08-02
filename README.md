# AgentWebCam CLI

A command-line tool designed for AI agents (Gemini, Codex, etc.) to capture snapshots and record video from a webcam for automated analysis.

## Features
- **List Cameras:** Discover available camera indices.
- **Snap Image:** Capture a high-quality frame.
- **Record Video:** Record fixed-duration video clips.

## Installation

### Python package

1. Ensure Python 3.9+ is installed.
2. Install the package and dependencies:
   ```bash
   pip install .
   ```
3. For development, install in editable mode with tests:
   ```bash
   pip install -e ".[test]"
   ```

### Windows release assets

Windows releases can include a standalone x64 executable and a portable ZIP. Each asset has an adjacent `.sha256` checksum file. See [Windows release and Package Foundry integration](docs/windows-package-foundry.md) for the local build, verification, release, and deployment-point workflow.

## Usage
### List available cameras
```bash
agentwebcam list
```

### Take a picture
```bash
agentwebcam snap --camera 0 --output snapshot.jpg
```

### Record a video (5 seconds) with motion detection and overlays
```bash
agentwebcam record --camera 0 --duration 30 --motion --overlay --output activity.mp4
```

### Create a timelapse
```bash
# Capture a frame every 5 seconds for 1 hour (3600s)
agentwebcam timelapse --duration 3600 --interval 5 --output daily_timelapse.mp4
```

### Tune camera settings
```bash
# Automatically adjust brightness
agentwebcam tune --auto

# Manually adjust
agentwebcam tune brightness 128
```

### Manage Presets
```bash
# Save current settings
agentwebcam preset save night-vision

# Apply saved settings
agentwebcam preset apply night-vision

# List all presets
agentwebcam preset list
```

### Launch the GUI
```bash
agentwebcam gui
```

## Advanced Features
- **Autotuning:** Automatically adjusts hardware settings to achieve optimal image balance.
- **Hardware Presets:** Save and load custom camera configurations for different environments (e.g., night, low-light).
- **Visual Overlays:** Burns real-time clock and event annotations directly into the video stream.
- **Motion Detection:** Saves disk space by only recording when significant movement is detected.
- **Microphone Support:** Record synchronized audio from any detected input device.
- **SRT Subtitles:** Generates sidecar subtitle files for post-capture analysis.

### macOS
- **Permissions:** You must grant Terminal (or your IDE) permission to access the Camera. If it doesn't prompt, check System Settings > Privacy & Security > Camera.
- **Backends:** Uses `AVFoundation`.

### Windows
- **Backends:** Uses `MSMF` or `DSHOW`.
- **Codecs:** Highly compatible with `mp4v`.

### Linux
- **Backends:** Uses `V4L2`.
- **Dependencies:** If using `opencv-python-headless`, ensure system libraries are present (e.g., `libgl1`).
- **Permissions:** Ensure your user is in the `video` group (e.g., `sudo usermod -aG video $USER`).

## Requirements
- Python 3.9+
- OpenCV (`opencv-python` or `opencv-python-headless`)
- `click`
- `numpy`
