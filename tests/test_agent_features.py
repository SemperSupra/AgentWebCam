import pytest
import base64
import json
import cv2
from unittest.mock import MagicMock, patch
from agentwebcam.webcam import get_camera_capabilities, capture_image_base64, set_ptz

@patch('cv2.VideoCapture')
def test_get_camera_capabilities(mock_vc):
    mock_cap = MagicMock()
    mock_vc.return_value = mock_cap
    mock_cap.isOpened.return_value = True
    
    # Mocking CAP_PROP_FRAME_WIDTH/HEIGHT to return requested values
    def mock_get(prop):
        if prop == cv2.CAP_PROP_FRAME_WIDTH:
            return getattr(mock_cap, '_w', 640)
        if prop == cv2.CAP_PROP_FRAME_HEIGHT:
            return getattr(mock_cap, '_h', 480)
        if prop in [cv2.CAP_PROP_PAN, cv2.CAP_PROP_TILT, cv2.CAP_PROP_ZOOM]:
            return 10.0
        return -1
    
    def mock_set(prop, val):
        if prop == cv2.CAP_PROP_FRAME_WIDTH: mock_cap._w = val
        if prop == cv2.CAP_PROP_FRAME_HEIGHT: mock_cap._h = val
        return True
        
    mock_cap.get.side_effect = mock_get
    mock_cap.set.side_effect = mock_set
    
    caps = get_camera_capabilities(0)
    assert caps['index'] == 0
    assert len(caps['resolutions']) > 0
    assert caps['features']['pan'] is True
    assert caps['features']['zoom'] is True
    assert caps['features']['autofocus'] is False

@patch('cv2.VideoCapture')
@patch('cv2.imencode')
def test_capture_image_base64(mock_encode, mock_vc):
    mock_cap = MagicMock()
    mock_vc.return_value = mock_cap
    mock_cap.isOpened.return_value = True
    mock_cap.read.return_value = (True, MagicMock())
    
    mock_encode.return_value = (True, b'fake_image_data')
    
    b64 = capture_image_base64(0)
    assert b64 == base64.b64encode(b'fake_image_data').decode('utf-8')

@patch('cv2.VideoCapture')
def test_set_ptz(mock_vc):
    mock_cap = MagicMock()
    mock_vc.return_value = mock_cap
    mock_cap.isOpened.return_value = True
    mock_cap.get.return_value = 50.0
    
    results = set_ptz(0, pan=50, zoom=100)
    assert results['pan'] == 50.0
    assert results['zoom'] == 50.0 # Mock returns 50
    assert 'tilt' not in results
