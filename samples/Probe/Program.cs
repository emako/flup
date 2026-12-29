using System.Text.Json;
using System.Runtime.InteropServices;
using Flup;

if (Client.DataDirectory is not { } data) return 1;
bool trial = Client.IsTrial;
if (trial && File.Exists(Path.Combine(AppContext.BaseDirectory, "fail-before-ready"))) return 2;
try
{
    await Client.ReadyAsync(1);
    string line = JsonSerializer.Serialize(new { version = Client.Version, args, trial, pid = Environment.ProcessId });
    await File.AppendAllTextAsync(Path.Combine(data, "launches.jsonl"), line + "\n");
    bool update=args.Contains("--sdk-update");
    if (File.Exists(Path.Combine(AppContext.BaseDirectory,"demo.txt")))
    {
        var offer = await Client.CheckAsync();
        if ((string?)offer["status"] == "available")
        {
            var target = (string?)offer["version"];
            update = Demo.MessageBoxW(0, $"当前版本 {Client.Version}\n发现新版本 {target}，现在更新并重新启动吗？", "flup · Probe", 0x24) == 6;
        }
        else
        {
            Demo.MessageBoxW(0, $"当前版本 {Client.Version}\n已是最新版本。\n\n启动记录保存在 {data}", "flup · Probe", 0x40);
        }
    }
    if (update)
    {
        if ((string?)(await Client.CheckAsync())["status"] != "available") return 4;
        var staged = await Client.StageAsync();
        await Client.BeginApplyAsync((Guid)staged["tx"]!);
    }
    if (args.Contains("--hold")) await Task.Delay(4000);
    return 0;
}
catch (Exception error)
{
    if (!Client.IsTrial && File.Exists(Path.Combine(AppContext.BaseDirectory,"demo.txt")))
        Demo.MessageBoxW(0, error.Message, "flup · Probe", 0x10);
    return 3;
}

static class Demo
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    public static extern int MessageBoxW(nint owner, string text, string caption, uint flags);
}
