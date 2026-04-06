import cv2
import time
import datetime
import uuid
import logging
import sys
import subprocess
import threading
import queue
import re
import base64
from pathlib import Path
# import sounddevice as sd  # Lazy import
# import soundfile as sf   # Lazy import
import numpy as np
import json

# moviepy 2.x usage
# from moviepy import VideoFileClip, AudioFileClip # Lazy import

logging.basicConfig(level=logging.INFO)
logger = logging.getLogger(__name__)

PRESETS_FILE = Path(".agentwebcam_presets.json")

COMMON_RESOLUTIONS = [
    (160, 120), (320, 240), (640, 480), (800, 600), 
    (1024, 768), (1280, 720), (1920, 1080), (3840, 2160)
]

def get_camera_capabilities(camera_index):
    """Probe for supported resolutions, hardware features (PTZ), and image properties."""
    backend = cv2.CAP_DSHOW if sys.platform == "win32" else cv2.CAP_ANY
    cap = cv2.VideoCapture(camera_index, backend)
    if not cap.isOpened():
        raise RuntimeError(f"Could not open camera {camera_index}")
    
    capabilities = {
        "index": camera_index,
        "resolutions": [],
        "features": {},
        "properties": {}
    }
    
    # Probe resolutions
    for w, h in COMMON_RESOLUTIONS:
        cap.set(cv2.CAP_PROP_FRAME_WIDTH, w)
        cap.set(cv2.CAP_PROP_FRAME_HEIGHT, h)
        actual_w = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
        actual_h = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
        if (actual_w, actual_h) not in capabilities["resolutions"]:
            capabilities["resolutions"].append((actual_w, actual_h))
    
    # Check for hardware features
    feature_map = {
        "pan": cv2.CAP_PROP_PAN,
        "tilt": cv2.CAP_PROP_TILT,
        "zoom": cv2.CAP_PROP_ZOOM,
        "autofocus": cv2.CAP_PROP_AUTOFOCUS,
        "focus": cv2.CAP_PROP_FOCUS
    }
    for feature, prop_id in feature_map.items():
        val = cap.get(prop_id)
        capabilities["features"][feature] = (val != -1)

    # Check for standard image properties
    for prop_name, prop_id in CAMERA_PROPS.items():
        val = cap.get(prop_id)
        capabilities["properties"][prop_name] = (val != -1)

    cap.release()
    return capabilities

def sanitize_filename(name):
    """Replace non-alphanumeric (plus _, -, .) with underscores and limit length."""
    sanitized = re.sub(r'[^a-zA-Z0-9_\-\.]', '_', str(name))
    return sanitized[:255]

def generate_filename(extension, prefix=None):
    """Generate a unique, sanitized filename with ISO8601 timestamp and random salt."""
    iso8601 = datetime.datetime.now().strftime("%Y-%m-%dT%H-%M-%S")
    salt = uuid.uuid4().hex[:6]
    sanitized_prefix = sanitize_filename(prefix) if prefix else ""
    prefix_str = f"{sanitized_prefix}_" if sanitized_prefix else ""
    return f"{prefix_str}{iso8601}_{salt}.{extension}"

def get_camera_names_windows():
    """Retrieve camera names on Windows using PowerShell."""
    try:
        cmd = ["powershell", "-NoProfile", "-Command", 
               "Get-CimInstance Win32_PnPEntity | Where-Object { $_.Service -eq 'usbvideo' } | Select-Object -ExpandProperty Caption"]
        result = subprocess.run(cmd, capture_output=True, text=True, timeout=5)
        if result.returncode == 0:
            return [line.strip() for line in result.stdout.strip().split("\n") if line.strip()]
    except Exception: pass
    return []

def get_camera_names_linux():
    """Retrieve camera names on Linux."""
    names = []
    try:
        v4l_path = Path("/sys/class/video4linux")
        if v4l_path.exists():
            for device_dir in sorted(v4l_path.glob("video*")):
                name_file = device_dir / "name"
                if name_file.exists():
                    names.append(name_file.read_text().strip())
    except Exception: pass
    return names

def get_camera_names_macos():
    """Retrieve camera names on macOS."""
    try:
        cmd = ["system_profiler", "SPCameraDataType"]
        result = subprocess.run(cmd, capture_output=True, text=True)
        if result.returncode == 0:
            return [line.strip() for line in result.stdout.split("\n") if ":" not in line and line.strip()]
    except Exception: pass
    return []

def list_available_cameras(limit=5, timeout=10):
    """Scan for available cameras and return a list of (index, name) with a timeout."""
    def _scan(q):
        try:
            available_cameras = []
            if sys.platform == "win32":
                try:
                    from pygrabber.dshow_graph import FilterGraph
                    devices = FilterGraph().get_input_devices()
                    for i, name in enumerate(devices):
                        available_cameras.append((i, name))
                    q.put(available_cameras)
                    return
                except Exception as e:
                    logger.warning(f"Pygrabber failed, falling back to manual scan: {e}")

            system_names = []
            if sys.platform == "linux": system_names = get_camera_names_linux()
            elif sys.platform == "darwin": system_names = get_camera_names_macos()
                
            for i in range(limit):
                backend = cv2.CAP_DSHOW if sys.platform == "win32" else cv2.CAP_ANY
                cap = cv2.VideoCapture(i, backend)
                if cap.isOpened():
                    name = system_names[i] if i < len(system_names) else f"Camera {i}"
                    available_cameras.append((i, name))
                    cap.release()
            q.put(available_cameras)
        except Exception as e:
            logger.error(f"Error scanning cameras: {e}")
            q.put([])

    q = queue.Queue()
    t = threading.Thread(target=_scan, args=(q,))
    t.daemon = True
    t.start()
    try:
        return q.get(timeout=timeout)
    except queue.Empty:
        logger.warning("Camera scan timed out.")
        return []

def list_available_microphones(timeout=5):
    """List available audio input devices with a timeout."""
    def _get_mics(q):
        try:
            import sounddevice as sd
            devices = sd.query_devices()
            mics = [(i, dev['name']) for i, dev in enumerate(devices) if dev['max_input_channels'] > 0]
            q.put(mics)
        except Exception as e:
            logger.error(f"Error listing microphones: {e}")
            q.put([])

    q = queue.Queue()
    t = threading.Thread(target=_get_mics, args=(q,))
    t.daemon = True
    t.start()
    try:
        return q.get(timeout=timeout)
    except queue.Empty:
        logger.warning("Microphone scan timed out.")
        return []

CAMERA_PROPS = {
    "brightness": cv2.CAP_PROP_BRIGHTNESS,
    "contrast": cv2.CAP_PROP_CONTRAST,
    "saturation": cv2.CAP_PROP_SATURATION,
    "hue": cv2.CAP_PROP_HUE,
    "gain": cv2.CAP_PROP_GAIN,
    "exposure": cv2.CAP_PROP_EXPOSURE
}

def set_camera_property(camera_index, prop_name, value):
    """Set a camera property like brightness or contrast."""
    if prop_name not in CAMERA_PROPS:
        raise ValueError(f"Unknown property: {prop_name}")
    
    cap = cv2.VideoCapture(camera_index, cv2.CAP_ANY)
    if not cap.isOpened():
        raise RuntimeError(f"Could not open camera {camera_index}")
    
    success = cap.set(CAMERA_PROPS[prop_name], value)
    actual = cap.get(CAMERA_PROPS[prop_name])
    cap.release()
    return success, actual

def autotune_camera(camera_index, target_mean=128):
    """Automatically adjust brightness to achieve a target mean pixel value."""
    cap = cv2.VideoCapture(camera_index, cv2.CAP_ANY)
    if not cap.isOpened():
        raise RuntimeError(f"Could not open camera {camera_index}")
    
    try:
        current_brightness = cap.get(cv2.CAP_PROP_BRIGHTNESS)
        logger.info(f"Starting autotune (initial brightness: {current_brightness})...")
        
        # Iteratively adjust brightness (up to 10 steps)
        for _ in range(10):
            # Warm up and grab frame
            for _ in range(5): cap.read()
            ret, frame = cap.read()
            if not ret or frame is None: break
            
            mean_val = np.mean(frame)
            logger.debug(f"Current mean brightness: {mean_val:.2f}")
            
            diff = target_mean - mean_val
            if abs(diff) < 10: break # Close enough
            
            # Simple proportional adjustment
            step = 5 if diff > 0 else -5
            current_brightness += step
            cap.set(cv2.CAP_PROP_BRIGHTNESS, current_brightness)
            
        final_brightness = cap.get(cv2.CAP_PROP_BRIGHTNESS)
        logger.info(f"Autotune complete (final brightness: {final_brightness}).")
        return final_brightness
    finally:
        cap.release()

class PresetManager:
    @staticmethod
    def load_presets():
        if PRESETS_FILE.exists():
            try:
                with open(PRESETS_FILE, "r") as f:
                    return json.load(f)
            except Exception: pass
        return {}

    @staticmethod
    def save_presets(presets):
        with open(PRESETS_FILE, "w") as f:
            json.dump(presets, f, indent=4)

    @staticmethod
    def save_current_as_preset(camera_index, device_name, preset_name):
        backend = cv2.CAP_DSHOW if sys.platform == "win32" else cv2.CAP_ANY
        cap = cv2.VideoCapture(camera_index, backend)
        if not cap.isOpened(): raise RuntimeError(f"Could not open camera {camera_index}")
        
        settings = {}
        for prop_name, prop_id in CAMERA_PROPS.items():
            val = cap.get(prop_id)
            if val != -1: settings[prop_name] = val
        cap.release()
        
        presets = PresetManager.load_presets()
        if device_name not in presets:
            presets[device_name] = {}
        presets[device_name][preset_name] = settings
        PresetManager.save_presets(presets)
        return settings

    @staticmethod
    def apply_preset(camera_index, device_name, preset_name):
        presets = PresetManager.load_presets()
        if device_name not in presets or preset_name not in presets[device_name]:
            raise ValueError(f"Preset '{preset_name}' not found for device '{device_name}'.")
        
        settings = presets[device_name][preset_name]
        backend = cv2.CAP_DSHOW if sys.platform == "win32" else cv2.CAP_ANY
        cap = cv2.VideoCapture(camera_index, backend)
        if not cap.isOpened(): raise RuntimeError(f"Could not open camera {camera_index}")
        
        applied = {}
        for prop_name, value in settings.items():
            if prop_name in CAMERA_PROPS:
                cap.set(CAMERA_PROPS[prop_name], value)
                applied[prop_name] = value
        cap.release()
        return applied

class AudioRecorder:
    def __init__(self, device_index=None, samplerate=44100):
        self.device_index = device_index
        self.samplerate = samplerate
        self.recording = []
        self._stop_event = threading.Event()

    def _callback(self, indata, frames, time, status):
        if status: print(status, file=sys.stderr)
        self.recording.append(indata.copy())

    def start(self):
        self._stop_event.clear()
        self.thread = threading.Thread(target=self._record)
        self.thread.start()

    def _record(self):
        import sounddevice as sd
        with sd.InputStream(samplerate=self.samplerate, device=self.device_index, channels=1, callback=self._callback):
            while not self._stop_event.is_set(): sd.sleep(100)

    def stop(self, output_path):
        self._stop_event.set()
        if hasattr(self, 'thread'): self.thread.join()
        if self.recording:
            import soundfile as sf
            audio_data = np.concatenate(self.recording, axis=0)
            sf.write(output_path, audio_data, self.samplerate)
            return True
        return False

class SRTBuilder:
    def __init__(self): self.entries = []
    def add_entry(self, start, end, text):
        if start < 0: start = 0
        if end <= start: end = start + 0.1
        self.entries.append({"start": start, "end": end, "text": text})
    def _format_time(self, seconds):
        h, m, s = int(seconds//3600), int((seconds%3600)//60), int(seconds%60)
        ms = int((seconds - int(seconds)) * 1000)
        return f"{h:02}:{m:02}:{s:02},{ms:03}"
    def build(self, output):
        with open(output, "w", encoding="utf-8") as f:
            for i, e in enumerate(self.entries, 1):
                f.write(f"{i}\n{self._format_time(e['start'])} --> {self._format_time(e['end'])}\n{e['text']}\n\n")

def stdin_listener(event_queue, stop_event):
    msvcrt = None
    if sys.platform == "win32": import msvcrt
    while not stop_event.is_set():
        if sys.platform == "win32":
            if msvcrt and msvcrt.kbhit():
                line = sys.stdin.readline()
                if line: event_queue.put((time.time(), line.strip()))
            else: time.sleep(0.1)
        else:
            import select
            ready, _, _ = select.select([sys.stdin], [], [], 0.1)
            if ready:
                line = sys.stdin.readline()
                if line: event_queue.put((time.time(), line.strip()))

def apply_overlay(frame, text, timestamp=True):
    """Burn text and timestamp onto the frame."""
    h, w = frame.shape[:2]
    font = cv2.FONT_HERSHEY_SIMPLEX
    scale = 0.6
    color = (255, 255, 255) # White
    thickness = 1
    
    if timestamp:
        ts_text = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S.%f")[:-3]
        cv2.putText(frame, ts_text, (10, h - 10), font, scale, color, thickness, cv2.LINE_AA)
    
    if text:
        cv2.putText(frame, f"EVENT: {text}", (10, 30), font, scale, (0, 255, 255), thickness, cv2.LINE_AA)
    return frame

def is_motion_detected(prev_frame, curr_frame, threshold=25):
    """Detect motion by comparing two frames."""
    if prev_frame is None: return True
    diff = cv2.absdiff(prev_frame, curr_frame)
    gray = cv2.cvtColor(diff, cv2.COLOR_BGR2GRAY)
    blur = cv2.GaussianBlur(gray, (5, 5), 0)
    _, thresh = cv2.threshold(blur, 20, 255, cv2.THRESH_BINARY)
    motion_score = np.sum(thresh) / (curr_frame.shape[0] * curr_frame.shape[1])
    return motion_score > threshold / 100.0

def get_motion_regions(prev_frame, curr_frame, threshold=25):
    """Detect motion regions and return bounding boxes."""
    if prev_frame is None: return []
    diff = cv2.absdiff(prev_frame, curr_frame)
    gray = cv2.cvtColor(diff, cv2.COLOR_BGR2GRAY)
    blur = cv2.GaussianBlur(gray, (5, 5), 0)
    _, thresh = cv2.threshold(blur, 20, 255, cv2.THRESH_BINARY)
    contours, _ = cv2.findContours(thresh, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    
    regions = []
    h, w = curr_frame.shape[:2]
    for cnt in contours:
        if cv2.contourArea(cnt) < (w * h * (threshold / 1000.0)): continue
        x, y, rw, rh = cv2.boundingRect(cnt)
        regions.append({
            "x": x, "y": y, "w": rw, "h": rh,
            "rel_x": round(x / w, 3), "rel_y": round(y / h, 3),
            "rel_w": round(rw / w, 3), "rel_h": round(rh / h, 3)
        })
    return regions

def capture_image(camera_index, output_path):
    cap = cv2.VideoCapture(camera_index, cv2.CAP_ANY)
    if not cap.isOpened(): raise RuntimeError(f"Could not open camera {camera_index}")
    try:
        for _ in range(10): cap.read()
        ret, frame = cap.read()
        if not ret or frame is None: raise RuntimeError("Failed to capture image")
        Path(output_path).parent.mkdir(parents=True, exist_ok=True)
        cv2.imwrite(str(output_path), frame)
    finally: cap.release()

def capture_image_base64(camera_index):
    """Capture a frame and return it as a base64 encoded string."""
    cap = cv2.VideoCapture(camera_index, cv2.CAP_ANY)
    if not cap.isOpened(): raise RuntimeError(f"Could not open camera {camera_index}")
    try:
        for _ in range(10): cap.read()
        ret, frame = cap.read()
        if not ret or frame is None: raise RuntimeError("Failed to capture image")
        _, buffer = cv2.imencode('.jpg', frame)
        return base64.b64encode(buffer).decode('utf-8')
    finally: cap.release()

def set_ptz(camera_index, pan=None, tilt=None, zoom=None):
    """Set Pan, Tilt, and Zoom properties if supported."""
    cap = cv2.VideoCapture(camera_index, cv2.CAP_ANY)
    if not cap.isOpened(): raise RuntimeError(f"Could not open camera {camera_index}")
    
    results = {}
    if pan is not None:
        cap.set(cv2.CAP_PROP_PAN, pan)
        results["pan"] = cap.get(cv2.CAP_PROP_PAN)
    if tilt is not None:
        cap.set(cv2.CAP_PROP_TILT, tilt)
        results["tilt"] = cap.get(cv2.CAP_PROP_TILT)
    if zoom is not None:
        cap.set(cv2.CAP_PROP_ZOOM, zoom)
        results["zoom"] = cap.get(cv2.CAP_PROP_ZOOM)
    
    cap.release()
    return results

def record_video(camera_index, output_path, duration, fps=30.0, resolution=(640, 480), 
                 audio=False, mic_index=None, subtitles=True, events_file=None, 
                 overlay=False, motion=False, motion_threshold=25, motion_metadata=False):
    output_path = Path(output_path)
    srt_path = output_path.with_suffix(".srt")
    meta_path = output_path.with_suffix(".json")
    temp_video = output_path.with_suffix(".temp.mp4")
    temp_audio = output_path.with_suffix(".temp.wav")
    
    cap = cv2.VideoCapture(camera_index, cv2.CAP_ANY)
    if not cap.isOpened(): raise RuntimeError(f"Could not open camera {camera_index}")
    
    try:
        cap.set(cv2.CAP_PROP_FRAME_WIDTH, resolution[0])
        cap.set(cv2.CAP_PROP_FRAME_HEIGHT, resolution[1])
        actual_w = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
        actual_h = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
        
        fourcc = cv2.VideoWriter_fourcc(*'mp4v')
        out = cv2.VideoWriter(str(temp_video), fourcc, fps, (actual_w, actual_h))
        
        recorder = None
        if audio:
            recorder = AudioRecorder(device_index=mic_index); recorder.start()
            
        srt = SRTBuilder() if subtitles else None
        event_queue = queue.Queue()
        stop_listener = threading.Event()
        if subtitles: threading.Thread(target=stdin_listener, args=(event_queue, stop_listener), daemon=True).start()

        start_time = time.time()
        logger.info(f"Recording to {output_path} (Motion: {motion}, Overlay: {overlay})...")
        
        prev_frame = None
        curr_event_text = ""
        event_expiry = 0
        real_time_events = []
        motion_log = []
        
        while (time.time() - start_time) < duration:
            ret, frame = cap.read()
            if not ret:
                logger.warning("Failed to read frame. Attempting to reconnect...")
                cap.release()
                time.sleep(2.0)
                cap = cv2.VideoCapture(camera_index, cv2.CAP_ANY)
                cap.set(cv2.CAP_PROP_FRAME_WIDTH, resolution[0])
                cap.set(cv2.CAP_PROP_FRAME_HEIGHT, resolution[1])
                continue
            
            # Handle Events
            while not event_queue.empty():
                ts, text = event_queue.get()
                real_time_events.append((ts - start_time, text))
                curr_event_text = text
                event_expiry = time.time() + 3.0
                logger.info(f"Event: {text}")
            
            if time.time() > event_expiry: curr_event_text = ""
            
            # Motion Detection
            if motion:
                if motion_metadata:
                    regions = get_motion_regions(prev_frame, frame, threshold=motion_threshold)
                    if regions:
                        motion_log.append({"time": round(time.time() - start_time, 3), "regions": regions})
                
                if not is_motion_detected(prev_frame, frame, threshold=motion_threshold):
                    prev_frame = frame.copy()
                    continue
            prev_frame = frame.copy()
            
            # Overlays
            if overlay: frame = apply_overlay(frame, curr_event_text)
            
            out.write(frame)
        
        out.release(); stop_listener.set()
        if recorder: recorder.stop(temp_audio)
        
        if motion_metadata and motion_log:
            with open(meta_path, "w") as f:
                json.dump({"motion": motion_log}, f, indent=4)
            
        if subtitles:
            total_duration = time.time() - start_time
            for i in range(int(total_duration * 10)):
                t = i * 0.1
                srt.add_entry(t, t + 0.1, f"Clock: {t:.2f}s | Frame: ~{int(t*fps)}")
            for rel_time, text in real_time_events: srt.add_entry(rel_time, rel_time + 3.0, f"EVENT: {text}")
            if events_file and Path(events_file).exists():
                with open(events_file, "r") as f:
                    try:
                        for e in json.load(f): srt.add_entry(e.get('time', 0), e.get('time', 0) + e.get('duration', 2), e.get('text', ''))
                    except: pass
            srt.build(str(srt_path))

        if audio and temp_audio.exists():
            from moviepy import VideoFileClip, AudioFileClip
            v_clip, a_clip = VideoFileClip(str(temp_video)), AudioFileClip(str(temp_audio))
            final = v_clip.with_audio(a_clip.with_duration(v_clip.duration))
            final.write_videofile(str(output_path), codec="libx264", audio_codec="aac", logger=None)
            v_clip.close(); a_clip.close(); temp_video.unlink(); temp_audio.unlink()
        else:
            if output_path.exists(): output_path.unlink()
            temp_video.rename(output_path)
    finally: cap.release()

def capture_timelapse(camera_index, output_path, total_duration, interval, fps=30):
    """Capture frames at intervals and create a timelapse video."""
    output_path = Path(output_path)
    cap = cv2.VideoCapture(camera_index, cv2.CAP_ANY)
    if not cap.isOpened(): raise RuntimeError(f"Could not open camera {camera_index}")
    
    try:
        ret, first_frame = cap.read()
        if not ret: raise RuntimeError("Could not read from camera")
        h, w = first_frame.shape[:2]
        
        fourcc = cv2.VideoWriter_fourcc(*'mp4v')
        out = cv2.VideoWriter(str(output_path), fourcc, fps, (w, h))
        
        start_time = time.time()
        logger.info(f"Starting timelapse: {total_duration}s total, {interval}s interval...")
        
        while (time.time() - start_time) < total_duration:
            ret, frame = cap.read()
            if not ret: break
            out.write(frame)
            time.sleep(interval)
            
        out.release()
        logger.info(f"Timelapse saved to {output_path}")
    finally: cap.release()
