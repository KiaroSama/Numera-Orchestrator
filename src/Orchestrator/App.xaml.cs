using System.IO;
using System.Windows;

namespace Orchestrator;

internal static class Log
{
    private static readonly string Folder = Path.Combine(AppContext.BaseDirectory, "logs");
    private static readonly string PathName = Path.Combine(Folder, $"Numera-Orchestrator_{DateTime.UtcNow:yyyy-MM-dd_HH-mm-ss}_UTC_{Environment.ProcessId}.log");
    public static void Event(string level, string component, string action)
    {
        try
        {
            Directory.CreateDirectory(Folder);
            File.AppendAllText(PathName, $"[{DateTime.UtcNow:O}] [{level}] [{component}] {action}\n");
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            System.Diagnostics.Trace.WriteLine(ex.GetType().Name);
        }
    }
}

public partial class App : Application
{
    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        Log.Event("INFO", "App", $"start version={typeof(App).Assembly.GetName().Version}");
        try
        {
            var store = Deployment.Personal();
            var catalog = Catalog.Read(store);
            if (e.Args.Length == 1 && e.Args[0] == "--install-defaults")
            {
                if (store.Read() is not null)
                    throw new InvalidOperationException("Existing installation. Use the editor to update settings.");
                store.Apply(Profile.Defaults(catalog), catalog, null);
                Log.Event("INFO", "Deployment", "installed defaults");
                Shutdown(0);
                return;
            }
            MainWindow = new MainWindow(store, catalog);
            MainWindow.Show();
        }
        catch (Exception ex)
        {
            Log.Event("ERROR", "Startup", ex.GetType().Name);
            if (!e.Args.Contains("--install-defaults"))
                MessageBox.Show(ex.Message, "Numera Orchestrator", MessageBoxButton.OK, MessageBoxImage.Error);
            Shutdown(1);
        }
    }

    protected override void OnExit(ExitEventArgs e)
    {
        Log.Event("INFO", "App", $"exit code={e.ApplicationExitCode}");
        base.OnExit(e);
    }
}
