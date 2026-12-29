# Flup for .NET

Reference `Flup.csproj` or install the local package in a .NET 8+ application. Run read-only initialization, validate data compatibility and then call the handshake before showing the main window or committing changes.

```csharp
using Flup;

try
{
    await Client.ReadyAsync(dataSchema: 1);
}
catch
{
    return 1;
}
// Normal application startup can now use Client.DataDirectory
```

Use the same data schema as the manifest's `dataWrite`. Reserve standard input and output during trial startup. The worker waits up to 30 seconds for Ready. A failed handshake must end the process. Outside a trial this call also acquires a shared lease until process exit. All processes that write shared data should participate. Use a reference to the actual data schema in your application and make migrations reversible.

```csharp
var offer = await Client.CheckAsync();
if ((string?)offer["status"] == "available")
{
    var ticket = await Client.StageAsync();
    // Finish user prompts and verify the staged release before accepting the restart
    await Client.BeginApplyAsync((Guid)ticket["tx"]!);
    return 0;
}
```

After acceptance the worker waits up to 60 seconds for application leases to close. Do not wait for the worker to finish before exiting. Alternatively call `await Client.ApplyOnNextLaunchAsync()` after staging. Inspect the installed version with `await Client.StatusAsync()`. An accepted handoff does not guarantee activation.

`Client.Version`, `Client.DataDirectory` and `Client.IsTrial` describe the current launch. The SDK expects the environment supplied by Launcher. Launching the application executable directly bypasses installation recovery.
