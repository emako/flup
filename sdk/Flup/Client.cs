using System.Buffers.Binary;
using System.Diagnostics;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Flup;

public static class Client
{
    // A shared read handle lasts until process exit, including background work
    static readonly Lazy<FileStream?> Lease = new(() =>
        Environment.GetEnvironmentVariable("FLUP_LEASE") is { } path
            ? File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read)
            : null);

    public static string? Version => Environment.GetEnvironmentVariable("FLUP_VERSION");
    public static string? DataDirectory => Environment.GetEnvironmentVariable("FLUP_DATA");
    public static bool IsTrial => Environment.GetEnvironmentVariable("FLUP_TRIAL") == "1";

    static async Task<JsonObject> ReadAsync(Stream input, CancellationToken ct)
    {
        byte[] prefix = new byte[4];
        await input.ReadExactlyAsync(prefix, ct);
        int size = BinaryPrimitives.ReadInt32LittleEndian(prefix);
        if (size is <= 0 or > 65536) throw new InvalidDataException("Invalid frame length");
        byte[] raw = new byte[size];
        await input.ReadExactlyAsync(raw, ct);
        return JsonNode.Parse(raw)?.AsObject() ?? throw new InvalidDataException("Missing frame");
    }

    /// Call after read-only initialization and before enabling writes or showing the main window.
    /// A failed or disconnected trial must terminate without committing application data.
    public static async Task ReadyAsync(uint dataSchema, CancellationToken ct = default)
    {
        _ = Lease.Value;
        if (!IsTrial) return;
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(ct);
        deadline.CancelAfter(TimeSpan.FromSeconds(35));
        ct = deadline.Token;
        using var input = Console.OpenStandardInput();
        using var output = Console.OpenStandardOutput();
        var message = await ReadAsync(input, ct);
        if ((string?)message["type"] != "Prepare" || (int?)message["protocol"] != 1 ||
            (uint?)message["dataSchema"] != dataSchema || !Guid.TryParse((string?)message["tx"], out _) ||
            ((string?)message["manifest"])?.Length != 64)
            throw new InvalidDataException("Unexpected trial");
        message["type"] = "Ready";
        byte[] raw = JsonSerializer.SerializeToUtf8Bytes(message);
        byte[] prefix = new byte[4];
        BinaryPrimitives.WriteInt32LittleEndian(prefix, raw.Length);
        await output.WriteAsync(prefix, ct);
        await output.WriteAsync(raw, ct);
        await output.FlushAsync(ct);
        message["type"] = "Commit";
        if (!JsonNode.DeepEquals(message, await ReadAsync(input, ct)))
            throw new InvalidDataException("Commit rejected");
        Environment.SetEnvironmentVariable("FLUP_TRIAL", null);
    }

    public static Task<JsonObject> CheckAsync() => RunAsync("check");
    public static Task<JsonObject> StageAsync() => RunAsync("stage");
    public static Task<JsonObject> StatusAsync() => RunAsync("status");
    public static Task<JsonObject> ApplyOnNextLaunchAsync() => RunAsync("apply", true);

    /// After acceptance, save work and exit. The worker waits for all SDK leases to close.
    public static async Task BeginApplyAsync(Guid ticket)
    {
        string launcher = Environment.GetEnvironmentVariable("FLUP_LAUNCHER")
            ?? throw new InvalidOperationException("Not running under flup");
        var start = new ProcessStartInfo(launcher) {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true,
            ArgumentList = { "--maintenance", "apply", "--quiet", "--handoff", ticket.ToString() }
        };
        using var process = Process.Start(start) ?? throw new IOException("Launcher unavailable");
        var reply = await process.StandardOutput.ReadLineAsync();
        var message = reply == null ? null : JsonNode.Parse(reply);
        if ((string?)message?["status"] != "accepted" || (Guid?)message?["tx"] != ticket)
            throw new IOException("Update handoff refused");
    }

    static async Task<JsonObject> RunAsync(string operation, bool defer = false)
    {
        string launcher = Environment.GetEnvironmentVariable("FLUP_LAUNCHER")
            ?? throw new InvalidOperationException("Not running under flup");
        var start = new ProcessStartInfo(launcher) {
            UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardOutput = true, RedirectStandardError = true,
            ArgumentList = { "--maintenance", operation, "--quiet" }
        };
        if (defer) start.ArgumentList.Add("--defer");
        for (int attempt = 0; ; attempt++)
        {
            using var process = Process.Start(start) ?? throw new IOException("Launcher unavailable");
            var stdout = process.StandardOutput.ReadToEndAsync();
            var stderr = process.StandardError.ReadToEndAsync();
            await process.WaitForExitAsync();
            await Task.WhenAll(stdout, stderr);
            // The worker may still be registering shell entries just after Commit
            if (process.ExitCode == 11 && attempt < 4 && operation is "check" or "status")
            {
                await Task.Delay(100 << attempt);
                continue;
            }
            if (process.ExitCode != 0)
                throw new IOException($"Maintenance failed ({process.ExitCode}): {await stderr}");
            string result = await stdout;
            return string.IsNullOrWhiteSpace(result) ? new JsonObject() : JsonNode.Parse(result)!.AsObject();
        }
    }
}
