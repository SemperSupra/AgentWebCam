// Alternate Program.cs for the pinned qualification checkout only.
using CameraMcp.Server.Configuration;
using CameraMcp.Server.Services;
using CameraMcp.Server.Tools;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Hosting;
using Microsoft.Extensions.Logging;

var host = Host.CreateApplicationBuilder(new HostApplicationBuilderSettings
{
    ContentRootPath = AppContext.BaseDirectory,
});
host.Logging.ClearProviders();
host.Logging.AddConsole(o => o.LogToStandardErrorThreshold = LogLevel.Trace);
host.Services.AddOptions<CameraMcpOptions>().BindConfiguration(CameraMcpOptions.SectionName);
host.Services.AddSingleton<IProcessRunner, ProcessRunner>();
host.Services.AddSingleton<IFFmpegLocator, FFmpegLocator>();
host.Services.AddSingleton<IStillCapturer, FFmpegStillCapturer>();
host.Services.AddSingleton<IVideoRecorder, FFmpegVideoRecorder>();
host.Services.AddSingleton<ISceneCapturer, FFmpegSceneCapturer>();
host.Services.AddSingleton<ICaptureStore, CaptureStore>();
host.Services.AddSingleton<ICameraService, CameraService>();
host.Services.AddMcpServer().WithTools<CameraTools>().WithStdioServerTransport();
await host.Build().RunAsync();
