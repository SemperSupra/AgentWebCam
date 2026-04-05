import pytest
from unittest.mock import MagicMock, patch
import sys
import numpy as np
from PySide6.QtWidgets import QApplication
from agentwebcam.gui import AgentWebCamGUI, CameraThread, launch_gui, JoypadWidget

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
    with patch('agentwebcam.gui.CameraThread.start'):
        with patch('agentwebcam.gui.AgentWebCamGUI.sync_camera_state'):
            gui = AgentWebCamGUI()
            assert gui.current_camera_index == 0
            assert gui.cam_combo.count() == 1
            assert gui.joypad is not None
            assert gui.zoom_slider is not None

@patch('agentwebcam.gui.set_camera_property')
@patch('agentwebcam.gui.list_available_cameras', return_value=[(0, "Test Cam")])
@patch('agentwebcam.gui.PresetManager.load_presets', return_value={})
def test_update_property(mock_presets, mock_cameras, mock_set_prop, qapp):
    with patch('agentwebcam.gui.CameraThread.start'):
        with patch('agentwebcam.gui.AgentWebCamGUI.sync_camera_state'):
            gui = AgentWebCamGUI()
            gui.update_property("brightness", 150)
            mock_set_prop.assert_called_with(0, "brightness", 150)

def test_joypad_logic(qapp):
    joypad = JoypadWidget()
    # Mock the emit
    mock_emit = MagicMock()
    joypad.changed.connect(mock_emit)
    
    # Simulate a move to the top right
    center = joypad.contentsRect().center()
    radius = joypad.width() // 2 - 10
    
    # Manually trigger update_pos with a specific point
    from PySide6.QtCore import QPoint
    joypad.update_pos(QPoint(center.x() + radius, center.y() - radius))
    
    # Should emit ~100, 100
    args, kwargs = mock_emit.call_args
    assert args[0] == pytest.approx(100, abs=1)
    assert args[1] == pytest.approx(100, abs=1)

def test_launch_gui_call(mocker, qapp):
    # Mock QApplication and exec
    mock_app_cls = mocker.patch('agentwebcam.gui.QApplication')
    mock_app_instance = mock_app_cls.return_value
    mock_gui_cls = mocker.patch('agentwebcam.gui.AgentWebCamGUI')
    mocker.patch('sys.exit')
    
    launch_gui()
    assert mock_app_cls.called
    assert mock_gui_cls.called
    assert mock_app_instance.exec.called
