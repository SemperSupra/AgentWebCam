import pytest
from unittest.mock import MagicMock, patch
import sys
import numpy as np
from PySide6.QtWidgets import QApplication
from agentwebcam.gui import AgentWebCamGUI, CameraThread, launch_gui, JoypadWidget, DeviceScannerThread

# We need a single QApplication for all tests
@pytest.fixture(scope="module")
def qapp():
    app = QApplication.instance()
    if app is None:
        app = QApplication(sys.argv)
    yield app

def test_camera_thread_init(qapp):
    thread = CameraThread(camera_index=1)
    assert thread.camera_index == 1
    assert not thread.running

@patch('agentwebcam.gui.list_available_cameras', return_value=[(0, "Test Cam")])
@patch('agentwebcam.gui.PresetManager.load_presets', return_value={})
def test_gui_init(mock_presets, mock_cameras, qapp):
    # Mocking threads to avoid background execution in tests
    with patch('agentwebcam.gui.CameraThread.start'):
        with patch('agentwebcam.gui.DeviceScannerThread.start') as mock_scanner_start:
            gui = AgentWebCamGUI()
            assert gui.current_camera_index == 0
            assert gui.joypad is not None
            mock_scanner_start.assert_called_once()

@patch('agentwebcam.gui.list_available_cameras', return_value=[(0, "Test Cam")])
def test_on_devices_scanned(mock_cameras, qapp):
    with patch('agentwebcam.gui.CameraThread.start'):
        with patch('agentwebcam.gui.DeviceScannerThread.start'):
            gui = AgentWebCamGUI()
            gui.on_devices_scanned([(0, "Test Cam")])
            assert gui.cam_combo.count() == 1
            assert gui.cam_combo.itemText(0) == "Test Cam"
            assert gui.cam_combo.isEnabled()

def test_joypad_logic(qapp):
    joypad = JoypadWidget()
    joypad.resize(200, 200) # Ensure size is set
    
    mock_emit = MagicMock()
    joypad.changed.connect(mock_emit)
    
    center = joypad.contentsRect().center()
    radius = joypad.width() // 2 - 10
    
    from PySide6.QtCore import QPoint
    # Move to a point that is within the radius but not at the extreme edge
    # to avoid rounding/scaling confusion in the test
    target_x = center.x() + radius // 2
    target_y = center.y() - radius // 2
    joypad.update_pos(QPoint(target_x, target_y))
    
    # Should emit ~50, 50
    args, kwargs = mock_emit.call_args
    assert args[0] == pytest.approx(50, abs=1)
    assert args[1] == pytest.approx(50, abs=1)

def test_launch_gui_call(mocker, qapp):
    mock_app_cls = mocker.patch('agentwebcam.gui.QApplication')
    mock_app_instance = mock_app_cls.return_value
    mock_gui_cls = mocker.patch('agentwebcam.gui.AgentWebCamGUI')
    mocker.patch('sys.exit')
    
    launch_gui()
    assert mock_app_cls.called
    assert mock_gui_cls.called
    assert mock_app_instance.exec.called
