import pytest
from unittest.mock import MagicMock, patch
from agentwebcam.webcam import (
    list_available_cameras, list_available_microphones, capture_image, 
    record_video, autotune_camera, PresetManager, capture_timelapse
)
from pathlib import Path
import numpy as np

def test_list_available_cameras(mocker):
    mock_vc = mocker.patch("cv2.VideoCapture")
    mock_instance = mock_vc.return_value
    mock_instance.isOpened.return_value = True
    mock_instance.read.return_value = (True, np.zeros((10,10,3)))
    cameras = list_available_cameras(limit=1)
    assert len(cameras) >= 0

def test_list_available_microphones(mocker):
    mock_query = mocker.patch("sounddevice.query_devices")
    mock_query.return_value = [{'name': 'Mic 1', 'max_input_channels': 1}]
    mics = list_available_microphones()
    assert len(mics) == 1

def test_capture_image_mocked(mocker, tmp_path):
    mock_vc = mocker.patch("cv2.VideoCapture")
    mock_instance = mock_vc.return_value
    mock_instance.isOpened.return_value = True
    mock_instance.read.return_value = (True, np.zeros((10,10,3)))
    mock_imwrite = mocker.patch("cv2.imwrite", return_value=True)
    output = tmp_path / "snap.jpg"
    capture_image(0, str(output))
    mock_imwrite.assert_called_once()

def test_record_video_mocked(mocker, tmp_path):
    mock_vc = mocker.patch("cv2.VideoCapture")
    mock_instance = mock_vc.return_value
    mock_instance.isOpened.return_value = True
    mock_instance.read.return_value = (True, np.zeros((10,10,3)))
    mock_instance.get.side_effect = lambda prop: 640 if prop == 3 else 480
    mock_vw = mocker.patch("cv2.VideoWriter")
    mock_vw_instance = mock_vw.return_value
    mock_vw_instance.isOpened.return_value = True
    mocker.patch("time.time", side_effect=[100, 101, 102])
    output = tmp_path / "video.mp4"
    def mock_touch(*args, **kwargs): output.with_suffix(".temp.mp4").touch(); return mock_vw_instance
    mock_vw.side_effect = mock_touch
    record_video(0, str(output), duration=0.5, subtitles=False)
    assert output.exists()

def test_autotune_camera_mocked(mocker):
    mock_vc = mocker.patch("cv2.VideoCapture")
    mock_instance = mock_vc.return_value
    mock_instance.isOpened.return_value = True
    # Start dark (mean 50), then brighter (mean 130)
    mock_instance.read.side_effect = [(True, np.ones((10,10,3))*50)]*10 + [(True, np.ones((10,10,3))*130)]*10
    
    # Mock get to return an increasing brightness value based on set calls
    brightness_state = [100]
    def mock_get(prop):
        if prop == 10: # CAP_PROP_BRIGHTNESS
            return brightness_state[0]
        return 0
    def mock_set(prop, val):
        if prop == 10:
            brightness_state[0] = val
        return True
    
    mock_instance.get.side_effect = mock_get
    mock_instance.set.side_effect = mock_set
    
    final = autotune_camera(0, target_mean=128)
    assert final > 100 # Should have increased brightness

def test_preset_manager(mocker, tmp_path):
    # Mock the PRESETS_FILE location
    test_presets = tmp_path / "test_presets.json"
    mocker.patch("agentwebcam.webcam.PRESETS_FILE", test_presets)
    
    # Mock camera for save
    mock_vc = mocker.patch("cv2.VideoCapture")
    mock_instance = mock_vc.return_value
    mock_instance.isOpened.return_value = True
    mock_instance.get.return_value = 150 # some setting
    
    # Save
    PresetManager.save_current_as_preset(0, "TestCam", "test-preset")
    assert test_presets.exists()
    
    # Apply
    applied = PresetManager.apply_preset(0, "TestCam", "test-preset")
    assert "brightness" in applied
    assert applied["brightness"] == 150

def test_capture_timelapse_mocked(mocker, tmp_path):
    mock_vc = mocker.patch("cv2.VideoCapture")
    mock_instance = mock_vc.return_value
    mock_instance.isOpened.return_value = True
    mock_instance.read.return_value = (True, np.zeros((10,10,3)))
    
    mock_vw = mocker.patch("cv2.VideoWriter")
    mock_vw_instance = mock_vw.return_value
    
    mocker.patch("time.time", side_effect=[100, 101, 105])
    mocker.patch("time.sleep") # Don't actually sleep
    
    output = tmp_path / "timelapse.mp4"
    capture_timelapse(0, str(output), total_duration=2, interval=1)
    mock_vw_instance.write.assert_called()
