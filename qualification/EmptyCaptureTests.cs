using CameraMcp.Server.Configuration;
using CameraMcp.Server.Models;
using CameraMcp.Server.Services;
using Microsoft.Extensions.Logging.Abstractions;
using Microsoft.Extensions.Options;

namespace CameraMcp.Tests.Integration;

// Copy to tests/CameraMcp.Tests/Integration in a disposable upstream checkout.
public class EmptyCaptureTests
{
    [Fact]
    public async Task EmptySourceMustFail()
    {
        var config = Options.Create(new CameraMcpOptions { FFmpegTimeoutSeconds = 15 });
        var locator = new FFmpegLocator(config);
        _ = locator.Resolve();
        var recorder = new FFmpegVideoRecorder(locator, new ProcessRunner(), config,
            NullLogger<FFmpegVideoRecorder>.Instance);
        var path = Path.Combine(Path.GetTempPath(), $"empty-{Guid.NewGuid():N}.mp4");
        var options = new VideoCaptureOptions
        {
            DurationSeconds = 1, Container = VideoContainer.Mp4, Codec = VideoCodec.H264, Fps = 15
        };
        try
        {
            var source = new[] { "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=15,trim=end_frame=0" };
            var result = await recorder.RecordAsync(source, options, path, CancellationToken.None);
            Assert.Fail($"Empty source accepted, bytes={result.FileSizeBytes}, poster={result.PosterFrame?.Length ?? 0}");
        }
        catch (CaptureFailedException)
        {
            // Expected. Run alongside the matching positive FFmpegPipelineTests control.
        }
        finally
        {
            File.Delete(path);
        }
    }
}
