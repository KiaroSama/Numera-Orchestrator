using System.IO;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Orchestrator;

internal sealed record Choice(string Model, string Effort);
internal sealed record Model(string Id, string[] Levels)
{
    public string Label => Regex.Replace(Id, @"^gpt-([0-9.]+)-([a-z])",
        m => $"GPT-{m.Groups[1]} {m.Groups[2].Value.ToUpperInvariant()}");
    public override string ToString() => Label;
}

internal sealed record Catalog(Model[] Models, bool FromCache)
{
    internal static readonly string[] Levels = ["low", "medium", "high", "xhigh", "max", "ultra"];

    public static Catalog Fallback()
    {
        string[] ids = ["gpt-6.3-astra", "gpt-6.2-astra", "gpt-6.2-sol", "gpt-6.1-terra",
            "gpt-6.1-sol", "gpt-6-astra", "gpt-6-sol", "gpt-6-luna", "gpt-5.6-luna"];
        return new(ids.Select(id => new Model(id, id.EndsWith("-luna", StringComparison.Ordinal)
            ? Levels[..5] : Levels)).ToArray(), false);
    }

    public static Catalog Read(Deployment store)
    {
        try
        {
            var file = new FileInfo(Path.Combine(store.Home, "models_cache.json"));
            if (!file.Exists || file.Attributes.HasFlag(FileAttributes.ReparsePoint) || file.Length > 16_777_216)
                return Fallback();
            using var doc = JsonDocument.Parse(File.ReadAllBytes(file.FullName));
            var models = new List<Model>();
            foreach (var entry in doc.RootElement.GetProperty("models").EnumerateArray())
            {
                if (entry.GetProperty("visibility").GetString() != "list") continue;
                var id = entry.GetProperty("slug").GetString();
                if (id is null || !Regex.IsMatch(id, @"\A[a-zA-Z0-9][a-zA-Z0-9._-]{0,79}\z")) continue;
                var offered = entry.GetProperty("supported_reasoning_levels").EnumerateArray()
                    .Select(item => item.GetProperty("effort").GetString()).ToArray();
                var levels = Levels.Where(level => offered.Contains(level)).ToArray();
                if (levels.Length > 0 && !models.Any(m => m.Id == id)) models.Add(new(id, levels));
            }
            if (models.Count > 0) return new(models.ToArray(), true);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException
            or KeyNotFoundException or InvalidOperationException)
        {
            Log.Event("WARN", "Catalog", ex.GetType().Name);
        }
        return Fallback();
    }
}

internal sealed record Profile(bool Automatic, Choice[] Roles, bool AutoSize = false, int MaxConcurrent = 1)
{
    public const int Limit = 16;
    [System.Text.Json.Serialization.JsonIgnore]
    public int ExecutorCount => Roles.Length - 3;

    // Preserve v1 positions (planner, first executor, light worker, reviewer).
    public static int Slot(int number) => number == 1 ? 1 : number + 2;

    public Profile Resize(int count, bool autoSize, int cap)
    {
        if (count < 1 || count > Limit || cap < 1 || cap > count)
            throw new InvalidOperationException("Check the executor count and parallel limit.");
        var roles = Roles.Take(count + 3).ToList();
        while (roles.Count < count + 3) roles.Add(Roles[1]);
        return new(Automatic, roles.ToArray(), autoSize, cap);
    }

    public int[] Plan(int packages) => Enumerable.Range(1,
        AutoSize ? Math.Clamp(packages, 1, ExecutorCount) : ExecutorCount).Select(Slot).ToArray();

    public bool SameAs(Profile other) => Automatic == other.Automatic && AutoSize == other.AutoSize
        && MaxConcurrent == other.MaxConcurrent && Roles.SequenceEqual(other.Roles);

    public bool ValidShape() => Roles is { Length: >= 4 and <= Limit + 3 }
        && MaxConcurrent >= 1 && MaxConcurrent <= ExecutorCount
        && Roles.All(role => role is { Model.Length: > 0, Effort.Length: > 0 });

    public static Profile Defaults(Catalog catalog)
    {
        Choice Pick(string preferred, string effort)
        {
            var item = catalog.Models.FirstOrDefault(x => x.Id == preferred) ?? catalog.Models.First();
            return new(item.Id, item.Levels.Contains(effort) ? effort : item.Levels.First());
        }
        return new(false, [Pick("gpt-6.3-astra", "high"), Pick("gpt-6.2-sol", "high"),
            Pick("gpt-6-luna", "high"), Pick("gpt-6.3-astra", "high")]);
    }

    public void Validate(Catalog catalog)
    {
        if (!ValidShape()) throw new InvalidOperationException("Check executor count, parallel limit and assignments.");
        for (var i = 0; i < Roles.Length; i++)
        {
            var role = Roles[i];
            if (role is null || !catalog.Models.Any(m => m.Id == role.Model && m.Levels.Contains(role.Effort)))
                throw new InvalidOperationException($"Select a supported model and effort for {Workflow.Name(i)}.");
        }
    }
}
