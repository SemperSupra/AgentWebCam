import sys
import cv2
import numpy as np
from PySide6.QtWidgets import (
    QApplication, QMainWindow, QWidget, QVBoxLayout, QHBoxLayout, 
    QLabel, QPushButton, QComboBox, QSlider, QGroupBox, QLineEdit,
    QListWidget, QMessageBox, QScrollArea
)
from PySide6.QtCore import Qt, QTimer, Slot, QThread, Signal, QPoint, QRect, QSize
from PySide6.QtGui import QImage, QPixmap, QPainter, QPen, QColor, QBrush
from .webcam import (
    list_available_cameras, list_available_microphones, 
    CAMERA_PROPS, set_camera_property, PresetManager, capture_image,
    get_camera_capabilities, set_ptz
)

PTZ_PROPS = {
    "pan": cv2.CAP_PROP_PAN,
    "tilt": cv2.CAP_PROP_TILT,
    "zoom": cv2.CAP_PROP_ZOOM,
    "focus": cv2.CAP_PROP_FOCUS
}

class JoypadWidget(QWidget):
    changed = Signal(float, float) # pan, tilt

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setMinimumSize(150, 150)
        self.setMaximumSize(200, 200)
        self.handle_pos = QPoint(75, 75)
        self.dragging = False

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing)
        
        rect = self.contentsRect()
        painter.setPen(QPen(Qt.gray, 2))
        painter.setBrush(QBrush(QColor(240, 240, 240)))
        painter.drawEllipse(rect)
        
        painter.setPen(QPen(Qt.lightGray, 1, Qt.DashLine))
        painter.drawLine(rect.left(), rect.center().y(), rect.right(), rect.center().y())
        painter.drawLine(rect.center().x(), rect.top(), rect.center().x(), rect.bottom())
        
        painter.setPen(QPen(Qt.black, 2))
        painter.setBrush(QBrush(QColor(100, 100, 255)))
        painter.drawEllipse(self.handle_pos.x() - 10, self.handle_pos.y() - 10, 20, 20)

    def mousePressEvent(self, event):
        if self.isEnabled():
            if event.button() == Qt.LeftButton:
                self.dragging = True
                self.update_pos(event.pos())

    def mouseMoveEvent(self, event):
        if self.dragging:
            self.update_pos(event.pos())

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.dragging = False

    def update_pos(self, point):
        center = self.contentsRect().center()
        radius = self.width() // 2 - 10
        diff = point - center
        dist = (diff.x()**2 + diff.y()**2)**0.5
        
        if dist > radius:
            scale = radius / dist
            self.handle_pos = center + diff * scale
        else:
            self.handle_pos = point
            
        self.update()
        
        pan = ((self.handle_pos.x() - center.x()) / radius) * 100
        tilt = (-(self.handle_pos.y() - center.y()) / radius) * 100
        self.changed.emit(pan, tilt)

    def set_values(self, pan, tilt):
        center = self.contentsRect().center()
        radius = self.width() // 2 - 10
        x = center.x() + (pan / 100.0) * radius
        y = center.y() - (tilt / 100.0) * radius
        self.handle_pos = QPoint(int(x), int(y))
        self.update()

class CameraThread(QThread):
    frame_ready = Signal(np.ndarray)

    def __init__(self, camera_index=0):
        super().__init__()
        self.camera_index = camera_index
        self.running = False
        self.cap = None

    def run(self):
        backend = cv2.CAP_DSHOW if sys.platform == "win32" else cv2.CAP_ANY
        self.cap = cv2.VideoCapture(self.camera_index, backend)
        self.running = True
        while self.running:
            ret, frame = self.cap.read()
            if ret:
                self.frame_ready.emit(frame)
            else:
                self.msleep(10)
        self.cap.release()

    def stop(self):
        self.running = False
        self.wait()

    def set_property(self, prop, value):
        if self.cap and self.cap.isOpened() and prop in CAMERA_PROPS:
            self.cap.set(CAMERA_PROPS[prop], value)
            
    def set_ptz(self, prop, value):
        if self.cap and self.cap.isOpened() and prop in PTZ_PROPS:
            if prop == "focus":
                self.cap.set(cv2.CAP_PROP_AUTOFOCUS, 0)
            self.cap.set(PTZ_PROPS[prop], value)

class DeviceScannerThread(QThread):
    devices_scanned = Signal(list)

    def run(self):
        cameras = list_available_cameras()
        self.devices_scanned.emit(cameras)

class AgentWebCamGUI(QMainWindow):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("AgentWebCam GUI")
        self.setMinimumSize(1000, 700)

        self.current_camera_index = 0
        self.current_device_name = ""
        self.camera_thread = None
        self.scanner_thread = None

        self.init_ui()
        self.start_device_scan()
        self.refresh_presets()

    def init_ui(self):
        central_widget = QWidget()
        self.setCentralWidget(central_widget)
        main_layout = QHBoxLayout(central_widget)

        # Left Side: Preview
        preview_widget = QWidget()
        preview_layout = QVBoxLayout(preview_widget)
        self.preview_label = QLabel("Scanning for cameras...")
        self.preview_label.setAlignment(Qt.AlignCenter)
        self.preview_label.setStyleSheet("background-color: black; color: white;")
        self.preview_label.setMinimumSize(640, 480)
        preview_layout.addWidget(self.preview_label)

        btn_layout = QHBoxLayout()
        self.snap_btn = QPushButton("Take Snapshot")
        self.snap_btn.setEnabled(False)
        self.snap_btn.clicked.connect(self.take_snapshot)
        btn_layout.addWidget(self.snap_btn)
        preview_layout.addLayout(btn_layout)

        main_layout.addWidget(preview_widget, 3)

        # Right Side: Controls
        scroll = QScrollArea()
        scroll.setWidgetResizable(True)
        controls_widget = QWidget()
        controls_layout = QVBoxLayout(controls_widget)
        scroll.setWidget(controls_widget)

        # Device Selection
        device_group = QGroupBox("Devices")
        device_layout = QVBoxLayout(device_group)
        self.cam_combo = QComboBox()
        self.cam_combo.addItem("Scanning...")
        self.cam_combo.setEnabled(False)
        self.cam_combo.currentIndexChanged.connect(self.change_camera)
        device_layout.addWidget(QLabel("Camera:"))
        device_layout.addWidget(self.cam_combo)
        controls_layout.addWidget(device_group)

        # PTZ Controls
        self.ptz_group = QGroupBox("PTZ & Focus")
        ptz_inner_layout = QVBoxLayout(self.ptz_group)
        
        joy_layout = QHBoxLayout()
        self.joypad = JoypadWidget()
        self.joypad.setEnabled(False)
        self.joypad.changed.connect(self.joypad_changed)
        joy_layout.addWidget(self.joypad)
        
        zoom_widget = QWidget()
        zoom_layout = QVBoxLayout(zoom_widget)
        self.zoom_slider = QSlider(Qt.Vertical)
        self.zoom_slider.setRange(0, 100)
        self.zoom_slider.setEnabled(False)
        self.zoom_slider.valueChanged.connect(lambda val: self.update_ptz("zoom", val))
        self.zoom_label = QLabel("Zoom")
        self.zoom_label.setEnabled(False)
        zoom_layout.addWidget(self.zoom_label)
        zoom_layout.addWidget(self.zoom_slider)
        joy_layout.addWidget(zoom_widget)
        
        ptz_inner_layout.addLayout(joy_layout)
        
        self.focus_slider = QSlider(Qt.Horizontal)
        self.focus_slider.setRange(0, 255)
        self.focus_slider.setEnabled(False)
        self.focus_slider.valueChanged.connect(lambda val: self.update_ptz("focus", val))
        self.focus_label = QLabel("Focus (Manual):")
        self.focus_label.setEnabled(False)
        ptz_inner_layout.addWidget(self.focus_label)
        ptz_inner_layout.addWidget(self.focus_slider)
        
        controls_layout.addWidget(self.ptz_group)

        # Camera Properties
        self.props_group = QGroupBox("Image Properties")
        props_inner_layout = QVBoxLayout(self.props_group)
        self.sliders = {}
        for prop_name in CAMERA_PROPS:
            label = QLabel(f"{prop_name.capitalize()}:")
            label.setEnabled(False)
            props_inner_layout.addWidget(label)
            slider = QSlider(Qt.Horizontal)
            slider.setRange(0, 255)
            slider.setEnabled(False)
            slider.valueChanged.connect(lambda val, p=prop_name: self.update_property(p, val))
            self.sliders[prop_name] = {"slider": slider, "label": label}
            props_inner_layout.addWidget(slider)
        controls_layout.addWidget(self.props_group)

        # Presets
        preset_group = QGroupBox("Presets (Per Device)")
        preset_inner_layout = QVBoxLayout(preset_group)
        self.preset_list = QListWidget()
        self.preset_name_input = QLineEdit()
        self.preset_name_input.setPlaceholderText("New Preset Name")
        save_preset_btn = QPushButton("Save Preset")
        save_preset_btn.clicked.connect(self.save_preset)
        apply_preset_btn = QPushButton("Apply Selected")
        apply_preset_btn.clicked.connect(self.apply_preset)

        preset_inner_layout.addWidget(self.preset_list)
        preset_inner_layout.addWidget(self.preset_name_input)
        preset_inner_layout.addWidget(save_preset_btn)
        preset_inner_layout.addWidget(apply_preset_btn)
        controls_layout.addWidget(preset_group)

        main_layout.addWidget(scroll, 1)

    def start_device_scan(self):
        self.scanner_thread = DeviceScannerThread()
        self.scanner_thread.devices_scanned.connect(self.on_devices_scanned)
        self.scanner_thread.start()

    @Slot(list)
    def on_devices_scanned(self, cameras):
        self.cam_combo.blockSignals(True)
        self.cam_combo.clear()
        if not cameras:
            self.cam_combo.addItem("No cameras found")
            self.preview_label.setText("No cameras found.")
        else:
            for index, name in cameras:
                self.cam_combo.addItem(name, index)
            self.cam_combo.setEnabled(True)
            self.snap_btn.setEnabled(True)
            self.cam_combo.setCurrentIndex(0)
            self.cam_combo.blockSignals(False)
            self.change_camera(0)

    def refresh_presets(self):
        self.preset_list.clear()
        if not self.current_device_name:
            return
        presets = PresetManager.load_presets()
        device_presets = presets.get(self.current_device_name, {})
        for name in device_presets:
            self.preset_list.addItem(name)

    def change_camera(self, index):
        if self.camera_thread:
            self.camera_thread.stop()
        
        camera_idx = self.cam_combo.currentData()
        device_name = self.cam_combo.currentText()
        
        if camera_idx is not None:
            self.current_camera_index = camera_idx
            self.current_device_name = device_name
            self.camera_thread = CameraThread(camera_idx)
            self.camera_thread.frame_ready.connect(self.update_preview)
            self.camera_thread.start()
            
            QTimer.singleShot(1000, self.sync_camera_state)
            self.refresh_presets()

    def sync_camera_state(self):
        if not self.camera_thread or not self.camera_thread.cap:
            return
        
        cap = self.camera_thread.cap
        
        try:
            caps = get_camera_capabilities(self.current_camera_index)
            features = caps.get("features", {})
            properties = caps.get("properties", {})
            
            # Sync Image Properties
            for prop_name, prop_id in CAMERA_PROPS.items():
                if prop_name in self.sliders:
                    supported = properties.get(prop_name, False)
                    self.sliders[prop_name]["slider"].setEnabled(supported)
                    self.sliders[prop_name]["label"].setEnabled(supported)
                    if supported:
                        val = cap.get(prop_id)
                        if val != -1:
                            self.sliders[prop_name]["slider"].blockSignals(True)
                            self.sliders[prop_name]["slider"].setValue(int(val))
                            self.sliders[prop_name]["slider"].blockSignals(False)
            
            # Sync PTZ & Focus
            self.joypad.setEnabled(features.get("pan", False) or features.get("tilt", False))
            
            supported_zoom = features.get("zoom", False)
            self.zoom_slider.setEnabled(supported_zoom)
            self.zoom_label.setEnabled(supported_zoom)
            
            supported_focus = features.get("focus", False)
            self.focus_slider.setEnabled(supported_focus)
            self.focus_label.setEnabled(supported_focus)
            
            if features.get("pan", False) or features.get("tilt", False):
                pan = cap.get(cv2.CAP_PROP_PAN)
                tilt = cap.get(cv2.CAP_PROP_TILT)
                self.joypad.blockSignals(True)
                self.joypad.set_values(pan if pan != -1 else 0, tilt if tilt != -1 else 0)
                self.joypad.blockSignals(False)
                
            if supported_zoom:
                zoom = cap.get(cv2.CAP_PROP_ZOOM)
                if zoom != -1:
                    self.zoom_slider.blockSignals(True)
                    self.zoom_slider.setValue(int(zoom))
                    self.zoom_slider.blockSignals(False)
            
            if supported_focus:
                focus = cap.get(cv2.CAP_PROP_FOCUS)
                if focus != -1:
                    self.focus_slider.blockSignals(True)
                    self.focus_slider.setValue(int(focus))
                    self.focus_slider.blockSignals(False)
                    
        except Exception as e:
            print(f"Error syncing camera state: {e}")

    @Slot(np.ndarray)
    def update_preview(self, frame):
        if len(frame.shape) < 3 or frame.shape[2] == 1:
            rgb_image = cv2.cvtColor(frame, cv2.COLOR_GRAY2RGB)
        else:
            rgb_image = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
        
        h, w, ch = rgb_image.shape
        bytes_per_line = ch * w
        qt_image = QImage(rgb_image.data, w, h, bytes_per_line, QImage.Format_RGB888)
        pixmap = QPixmap.fromImage(qt_image)
        self.preview_label.setPixmap(pixmap.scaled(self.preview_label.size(), Qt.KeepAspectRatio))

    def update_property(self, prop, value):
        try:
            if self.camera_thread and self.camera_thread.isRunning():
                self.camera_thread.set_property(prop, value)
            else:
                set_camera_property(self.current_camera_index, prop, value)
        except Exception as e:
            print(f"Error setting property: {e}")
            
    def update_ptz(self, prop, value):
        try:
            if self.camera_thread and self.camera_thread.isRunning():
                self.camera_thread.set_ptz(prop, value)
            else:
                set_ptz(self.current_camera_index, **{prop: value})
        except Exception as e:
            print(f"Error setting PTZ: {e}")

    def joypad_changed(self, pan, tilt):
        self.update_ptz("pan", pan)
        self.update_ptz("tilt", tilt)

    def save_preset(self):
        name = self.preset_name_input.text().strip()
        if not name:
            QMessageBox.warning(self, "Warning", "Please enter a preset name.")
            return
        try:
            PresetManager.save_current_as_preset(self.current_camera_index, self.current_device_name, name)
            self.refresh_presets()
            self.preset_name_input.clear()
        except Exception as e:
            QMessageBox.critical(self, "Error", f"Failed to save preset: {e}")

    def apply_preset(self):
        item = self.preset_list.currentItem()
        if not item:
            return
        name = item.text()
        try:
            applied = PresetManager.apply_preset(self.current_camera_index, self.current_device_name, name)
            for prop, val in applied.items():
                if prop in self.sliders:
                    self.sliders[prop]["slider"].blockSignals(True)
                    self.sliders[prop]["slider"].setValue(int(val))
                    self.sliders[prop]["slider"].blockSignals(False)
            if "pan" in applied or "tilt" in applied:
                self.joypad.blockSignals(True)
                self.joypad.set_values(applied.get("pan", 0), applied.get("tilt", 0))
                self.joypad.blockSignals(False)
            if "zoom" in applied:
                self.zoom_slider.blockSignals(True)
                self.zoom_slider.setValue(int(applied["zoom"]))
                self.zoom_slider.blockSignals(False)
            if "focus" in applied:
                self.focus_slider.blockSignals(True)
                self.focus_slider.setValue(int(applied["focus"]))
                self.focus_slider.blockSignals(False)
        except Exception as e:
            QMessageBox.critical(self, "Error", f"Failed to apply preset: {e}")

    def take_snapshot(self):
        try:
            filename = f"snapshot_{self.current_camera_index}.jpg"
            capture_image(self.current_camera_index, filename)
            QMessageBox.information(self, "Success", f"Snapshot saved to {filename}")
        except Exception as e:
            QMessageBox.critical(self, "Error", f"Failed to capture image: {e}")

    def closeEvent(self, event):
        if self.camera_thread:
            self.camera_thread.stop()
        if self.scanner_thread:
            self.scanner_thread.wait()
        event.accept()

def launch_gui():
    app = QApplication(sys.argv)
    window = AgentWebCamGUI()
    window.show()
    sys.exit(app.exec())
