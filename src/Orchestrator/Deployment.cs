using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace Orchestrator;

internal sealed record Receipt(int Version, Profile Settings, Dictionary<string, string> Hashes, Guid Revision);

internal sealed class Deployment
{
    private const string State = "skills/orchestrator/installation.json";
    private static readonly HashSet<string> Allowed = Workflow.Files(Profile.Limit).ToHashSet(StringComparer.Ordinal);
    public string Home { get; }

    public static Deployment Personal()
    {
        var path = Environment.GetEnvironmentVariable("CODEX_HOME");
        if (string.IsNullOrWhiteSpace(path))
            path = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".codex");
        return new Deployment(path);
    }

    public Deployment(string path)
    {
        if (!Path.IsPathFullyQualified(path) || !Directory.Exists(path))
            throw new InvalidOperationException("Open Codex Desktop first to create your personal Codex folder.");
        var dir = new DirectoryInfo(path);
        Home = (dir.ResolveLinkTarget(true) ?? dir).FullName;
    }

    private string Target(string relative)
    {
        if (relative != State && !Allowed.Contains(relative))
            throw new InvalidOperationException("Unrecognized installation path.");
        var current = Home;
        foreach (var part in relative.Split('/'))
        {
            current = Path.Combine(current, part);
            try
            {
                if (File.GetAttributes(current).HasFlag(FileAttributes.ReparsePoint))
                    throw new InvalidOperationException($"Linked path blocked: {current}");
            }
            catch (FileNotFoundException) { break; }
            catch (DirectoryNotFoundException) { break; }
        }
        return Path.Combine(Home, relative.Replace('/', Path.DirectorySeparatorChar));
    }

    private static string Hash(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes));

    public Receipt? Read()
    {
        var state = Target(State);
        if (!File.Exists(state)) return null;
        var saved = JsonSerializer.Deserialize<Receipt>(File.ReadAllBytes(state));
        if (saved is not { Version: 1 or 2, Settings: not null, Hashes: not null }
            || !saved.Settings.ValidShape() || saved.Revision == Guid.Empty
            || (saved.Version == 1 && saved.Settings.ExecutorCount != 1)
            || !Workflow.Files(saved.Settings.ExecutorCount).ToHashSet(StringComparer.Ordinal).SetEquals(saved.Hashes.Keys))
            throw new InvalidOperationException("Installation record is incomplete. Restore the original installation.json.");
        return saved;
    }

    public Receipt Apply(Profile profile, Catalog catalog, Receipt? expected)
    {
        profile.Validate(catalog);
        var rendered = Workflow.Render(profile).ToDictionary(p => p.Key, p => Encoding.UTF8.GetBytes(p.Value));
        var next = new Receipt(2, profile, rendered.ToDictionary(p => p.Key, p => Hash(p.Value)), Guid.NewGuid());
        rendered[State] = JsonSerializer.SerializeToUtf8Bytes(next, new JsonSerializerOptions { WriteIndented = true });
        Commit(rendered, expected);
        return next;
    }

    public void Remove(Receipt expected) => Commit([], expected);

    private void Commit(Dictionary<string, byte[]> next, Receipt? expected)
    {
        using var gate = new Mutex(false, @"Local\Orchestrator-Codex-Roles-v1");
        bool held;
        try { held = gate.WaitOne(TimeSpan.FromSeconds(3)); }
        catch (AbandonedMutexException) { held = true; }
        if (!held) throw new InvalidOperationException("Another update is running. Try again.");
        try
        {
            var saved = Read();
            if (saved?.Revision != expected?.Revision)
                throw new InvalidOperationException("Settings changed in another window. Reopen Numera Orchestrator.");
            var old = new Dictionary<string, byte[]?>();
            var previous = saved == null ? Array.Empty<string>() : Workflow.Files(saved.Settings.ExecutorCount);
            var paths = previous.Union(next.Keys, StringComparer.Ordinal).Where(k => k != State).Append(State).ToArray();
            foreach (var name in paths)
            {
                var path = Target(name);
                var data = File.Exists(path) ? File.ReadAllBytes(path) : null;
                var owned = saved != null && (name == State || saved.Hashes.ContainsKey(name));
                if (Directory.Exists(path) || (!owned && data is not null))
                    throw new InvalidOperationException($"Existing file or directory protected: {name}");
                if (owned && saved != null && (data is null || (name != State && Hash(data) != saved.Hashes[name])))
                    throw new InvalidOperationException($"Local changes protected. Restore or back up {name} before retrying.");
                old[name] = data;
            }
            var written = new Stack<string>();
            try
            {
                foreach (var name in paths)
                {
                    var path = Target(name);
                    var data = next.GetValueOrDefault(name);
                    if (Equal(old[name], data)) continue;
                    Write(path, data, old[name]);
                    written.Push(name);
                    if (!Equal(data, File.Exists(path) ? File.ReadAllBytes(path) : null))
                        throw new IOException($"Could not verify {name}.");
                }
            }
            catch (Exception error)
            {
                var failed = new List<string>();
                while (written.TryPop(out var name))
                {
                    try { Write(Target(name), old[name], next.GetValueOrDefault(name)); }
                    catch (Exception rollback) when (rollback is IOException or UnauthorizedAccessException or InvalidOperationException)
                    {
                        failed.Add(name);
                    }
                }
                if (failed.Count != 0)
                    throw new IOException($"Rollback incomplete. Inspect {string.Join(", ", failed)}.", error);
                throw;
            }
        }
        finally { gate.ReleaseMutex(); }
    }

    private static bool Equal(byte[]? a, byte[]? b) =>
        a is null ? b is null : b is not null && a.AsSpan().SequenceEqual(b);

    private static void Write(string path, byte[]? data, byte[]? expected)
    {
        var parent = Path.GetDirectoryName(path) ?? throw new IOException("Missing destination directory.");
        Directory.CreateDirectory(parent);
        var temp = Path.Combine(parent, $".orch-{Guid.NewGuid():N}.tmp");
        try
        {
            if (data != null)
            {
                using var output = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None);
                output.Write(data);
                output.Flush(true);
            }
            if (!Equal(expected, File.Exists(path) ? File.ReadAllBytes(path) : null))
                throw new IOException($"Concurrent edit protected: {Path.GetFileName(path)}");
            if (data == null) File.Delete(path);
            else if (expected == null) File.Move(temp, path);
            else File.Replace(temp, path, null);
        }
        finally { if (File.Exists(temp)) File.Delete(temp); }
    }
}
