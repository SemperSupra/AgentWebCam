import click
import sys
from pathlib import Path
from .webcam import (
    list_available_cameras, list_available_microphones, capture_image, 
    record_video, generate_filename, sanitize_filename, capture_timelapse, 
    set_camera_property, autotune_camera, PresetManager
)

@click.group()
def cli():
    """CLI tool for AI agents to interact with webcams."""
    pass

@cli.command()
@click.option('--limit', default=10, help='Maximum number of indices to check.')
def list(limit):
    """List available cameras and microphones."""
    click.echo("Scanning for available cameras...")
    cameras = list_available_cameras(limit)
    if not cameras:
        click.echo("No cameras found.")
    else:
        click.echo("Available cameras:")
        for index, name in cameras:
            click.echo(f"  [{index}] {name}")
            
    click.echo("\nScanning for available microphones...")
    mics = list_available_microphones()
    if not mics:
        click.echo("No microphones found.")
    else:
        click.echo("Available microphones:")
        for index, name in mics:
            click.echo(f"  [{index}] {name}")

def get_final_output_path(output, prefix, extension):
    if not output:
        return generate_filename(extension, prefix)
    output_path = Path(output)
    sanitized_name = sanitize_filename(output_path.name)
    if not sanitized_name.lower().endswith(f".{extension.lower()}"):
        sanitized_name += f".{extension}"
    return str(output_path.parent / sanitized_name)

@cli.command()
@click.option('--camera', default=0, help='Camera index to use.')
@click.option('--output', default=None, help='Path to save the image.')
@click.option('--prefix', default='snap', help='Prefix for the auto-generated filename.')
def snap(camera, output, prefix):
    """Capture a single image from the webcam."""
    try:
        final_output = get_final_output_path(output, prefix, "jpg")
        capture_image(camera, final_output)
        click.echo(f"Captured image from camera {camera} to {final_output}")
    except Exception as e:
        click.echo(f"Error: {str(e)}", err=True)
        sys.exit(1)

@cli.command()
@click.option('--camera', default=0, help='Camera index to use.')
@click.option('--output', default=None, help='Path to save the video.')
@click.option('--prefix', default='video', help='Prefix for the auto-generated filename.')
@click.option('--duration', default=5, type=int, help='Duration in seconds.')
@click.option('--width', default=640, help='Video width.')
@click.option('--height', default=480, help='Video height.')
@click.option('--fps', default=30.0, help='Frames per second.')
@click.option('--audio/--no-audio', default=False, help='Enable/disable audio recording.')
@click.option('--mic', default=None, type=int, help='Microphone index to use.')
@click.option('--subtitles/--no-subtitles', default=True, help='Enable/disable SRT subtitle generation.')
@click.option('--overlay/--no-overlay', default=True, help='Enable/disable visual time/event overlays.')
@click.option('--motion/--no-motion', default=False, help='Only record frames when motion is detected.')
@click.option('--motion-threshold', default=25, type=int, help='Sensitivity for motion detection (1-100).')
@click.option('--events-file', default=None, type=click.Path(exists=True), help='JSON file containing pre-defined events.')
def record(camera, output, prefix, duration, width, height, fps, audio, mic, subtitles, overlay, motion, motion_threshold, events_file):
    """Record video from the webcam for a specified duration."""
    try:
        final_output = get_final_output_path(output, prefix, "mp4")
        record_video(camera, final_output, duration, 
                     fps=fps, resolution=(width, height), 
                     audio=audio, mic_index=mic, 
                     subtitles=subtitles, events_file=events_file,
                     overlay=overlay, motion=motion, motion_threshold=motion_threshold)
        click.echo(f"Recorded video from camera {camera} for {duration} seconds to {final_output}")
    except Exception as e:
        click.echo(f"Error: {str(e)}", err=True)
        sys.exit(1)

@cli.command()
@click.option('--camera', default=0, help='Camera index to use.')
@click.option('--output', default=None, help='Path to save the timelapse video.')
@click.option('--prefix', default='timelapse', help='Prefix for the auto-generated filename.')
@click.option('--duration', default=60, type=int, help='Total real-world duration to capture (seconds).')
@click.option('--interval', default=5, type=int, help='Seconds between each frame.')
@click.option('--fps', default=30, help='Playback frame rate of the resulting video.')
def timelapse(camera, output, prefix, duration, interval, fps):
    """Capture a series of frames at intervals and create a timelapse video."""
    try:
        final_output = get_final_output_path(output, prefix, "mp4")
        capture_timelapse(camera, final_output, duration, interval, fps)
        click.echo(f"Timelapse saved to {final_output}")
    except Exception as e:
        click.echo(f"Error: {str(e)}", err=True)
        sys.exit(1)

@cli.command()
@click.option('--camera', default=0, help='Camera index to use.')
@click.option('--auto', is_flag=True, help='Automatically adjust brightness.')
@click.argument('prop', required=False)
@click.argument('value', type=float, required=False)
def tune(camera, auto, prop, value):
    """Adjust camera properties like brightness, contrast, or use --auto."""
    try:
        if auto:
            final_val = autotune_camera(camera)
            click.echo(f"Autotune complete. Final brightness: {final_val}")
            return
        
        if not prop or value is None:
            click.echo("Error: Must provide property and value if not using --auto.", err=True)
            sys.exit(1)
            
        success, actual = set_camera_property(camera, prop, value)
        if success:
            click.echo(f"Successfully set {prop} to {value} (Actual value: {actual})")
        else:
            click.echo(f"Failed to set {prop}. (Current value: {actual})")
    except Exception as e:
        click.echo(f"Error: {str(e)}", err=True)
        sys.exit(1)

@click.group()
def preset():
    """Manage camera setting presets."""
    pass

@preset.command(name="save")
@click.argument("name")
@click.option('--camera', default=0, help='Camera index to save from.')
def preset_save(name, camera):
    """Save current camera settings to a named preset."""
    try:
        settings = PresetManager.save_current_as_preset(camera, name)
        click.echo(f"Saved preset '{name}': {settings}")
    except Exception as e:
        click.echo(f"Error: {str(e)}", err=True)
        sys.exit(1)

@preset.command(name="apply")
@click.argument("name")
@click.option('--camera', default=0, help='Camera index to apply to.')
def preset_apply(name, camera):
    """Apply a named preset to the camera."""
    try:
        applied = PresetManager.apply_preset(camera, name)
        click.echo(f"Applied preset '{name}': {applied}")
    except Exception as e:
        click.echo(f"Error: {str(e)}", err=True)
        sys.exit(1)

@preset.command(name="list")
def preset_list():
    """List all saved presets."""
    presets = PresetManager.load_presets()
    if not presets:
        click.echo("No presets found.")
    else:
        click.echo("Available presets:")
        for name in presets:
            click.echo(f"  - {name}")

cli.add_command(preset)

if __name__ == '__main__':
    cli()
