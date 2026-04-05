import pytest
from click.testing import CliRunner
from agentwebcam.cli import cli
from unittest.mock import MagicMock

def test_cli_help():
    runner = CliRunner()
    result = runner.invoke(cli, ["--help"])
    assert result.exit_code == 0
    assert "CLI tool for AI agents" in result.output

def test_cli_list(mocker):
    mocker.patch("agentwebcam.cli.list_available_cameras", return_value=[(0, "Cam 0")])
    mocker.patch("agentwebcam.cli.list_available_microphones", return_value=[(1, "Mic 1")])
    runner = CliRunner()
    result = runner.invoke(cli, ["list"])
    assert result.exit_code == 0
    assert "Cam 0" in result.output

def test_cli_snap(mocker):
    mock_capture = mocker.patch("agentwebcam.cli.capture_image")
    runner = CliRunner()
    with runner.isolated_filesystem():
        result = runner.invoke(cli, ["snap", "--prefix", "test_snap"])
        assert result.exit_code == 0
        assert "Captured image" in result.output
        mock_capture.assert_called_once()

def test_cli_record(mocker):
    mock_record = mocker.patch("agentwebcam.cli.record_video")
    runner = CliRunner()
    with runner.isolated_filesystem():
        result = runner.invoke(cli, ["record", "--duration", "1", "--prefix", "test_video"])
        assert result.exit_code == 0
        mock_record.assert_called_once()

def test_cli_timelapse(mocker):
    mock_timelapse = mocker.patch("agentwebcam.cli.capture_timelapse")
    runner = CliRunner()
    with runner.isolated_filesystem():
        result = runner.invoke(cli, ["timelapse", "--duration", "10", "--interval", "1"])
        assert result.exit_code == 0
        assert "Timelapse saved" in result.output
        mock_timelapse.assert_called_once()

def test_cli_tune_manual(mocker):
    mock_tune = mocker.patch("agentwebcam.cli.set_camera_property", return_value=(True, 128))
    runner = CliRunner()
    result = runner.invoke(cli, ["tune", "brightness", "128"])
    assert result.exit_code == 0
    assert "Successfully set brightness" in result.output
    mock_tune.assert_called_once()

def test_cli_tune_auto(mocker):
    mock_auto = mocker.patch("agentwebcam.cli.autotune_camera", return_value=150)
    runner = CliRunner()
    result = runner.invoke(cli, ["tune", "--auto"])
    assert result.exit_code == 0
    assert "Autotune complete" in result.output
    mock_auto.assert_called_once()

def test_cli_presets(mocker):
    mocker.patch("agentwebcam.cli.PresetManager.save_current_as_preset", return_value={"brightness": 128})
    mocker.patch("agentwebcam.cli.PresetManager.apply_preset", return_value={"brightness": 128})
    mocker.patch("agentwebcam.cli.PresetManager.load_presets", return_value={"night": {}})
    
    runner = CliRunner()
    
    # Save
    res = runner.invoke(cli, ["preset", "save", "night"])
    assert res.exit_code == 0
    assert "Saved preset 'night'" in res.output
    
    # List
    res = runner.invoke(cli, ["preset", "list"])
    assert res.exit_code == 0
    assert "night" in res.output
    
    # Apply
    res = runner.invoke(cli, ["preset", "apply", "night"])
    assert res.exit_code == 0
    assert "Applied preset 'night'" in res.output

def test_cli_gui(mocker):
    mock_launch = mocker.patch("agentwebcam.gui.launch_gui")
    runner = CliRunner()
    result = runner.invoke(cli, ["gui"])
    assert result.exit_code == 0
    mock_launch.assert_called_once()
