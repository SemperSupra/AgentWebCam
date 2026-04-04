import pytest
import numpy as np
from agentwebcam.webcam import sanitize_filename, generate_filename, SRTBuilder, is_motion_detected, apply_overlay
import re

def test_sanitize_filename():
    assert sanitize_filename("hello.jpg") == "hello.jpg"
    assert sanitize_filename("hello:world/test.jpg") == "hello_world_test.jpg"
    assert sanitize_filename("!@#$%^&*()") == "__________"
    assert sanitize_filename("  spaces  ") == "__spaces__"
    assert len(sanitize_filename("a" * 300)) == 255

def test_generate_filename():
    name = generate_filename("mp4", "test")
    assert name.startswith("test_")
    assert name.endswith(".mp4")
    assert re.search(r'\d{4}-\d{2}-\d{2}T\d{2}-\d{2}-\d{2}', name)
    assert len(name.split("_")[-1].split(".")[0]) == 6

def test_srt_builder(tmp_path):
    srt = SRTBuilder()
    srt.add_entry(0, 2.5, "Hello World")
    output = tmp_path / "test.srt"
    srt.build(str(output))
    content = output.read_text(encoding="utf-8")
    assert "00:00:00,000 --> 00:00:02,500" in content

def test_motion_detection():
    # Identical black frames -> No motion
    f1 = np.zeros((100, 100, 3), dtype=np.uint8)
    f2 = np.zeros((100, 100, 3), dtype=np.uint8)
    assert not is_motion_detected(f1, f2)
    
    # Very different frames -> Motion
    f3 = np.ones((100, 100, 3), dtype=np.uint8) * 255
    assert is_motion_detected(f1, f3)

def test_apply_overlay():
    frame = np.zeros((480, 640, 3), dtype=np.uint8)
    overlayed = apply_overlay(frame.copy(), "Test Event")
    assert overlayed.shape == frame.shape
    # Ensure it's not the same pixel values (assuming text/timestamp drew something)
    assert not np.array_equal(frame, overlayed)
