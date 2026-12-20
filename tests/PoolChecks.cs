using System.IO;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using Orchestrator;

internal static partial class Program
{
    private static ComboBox[] Boxes(StackPanel panel) => panel.Children.OfType<Grid>()
        .Where(row => row.Visibility == Visibility.Visible).SelectMany(row => row.Children.OfType<ComboBox>()).ToArray();

    private static void CheckPoolEditor(MainWindow window, Deployment store)
    {
        window.ExecutorPage.IsChecked = true;
        window.AutoCount.IsChecked = true;
        window.PoolCount.SelectedItem = 6;
        window.ParallelCount.SelectedItem = 3;
        var boxes = Boxes(window.ExecutorRows);
        Verify(boxes.Length == 12 && window.Manual.IsChecked == true, "Auto count independent from activation");
        boxes[2].SelectedIndex = 7;
        boxes[3].SelectedItem = "Medium";
        boxes[10].SelectedIndex = 0;
        boxes[11].SelectedItem = "Ultra";
        Verify(boxes[1].SelectedItem as string == "High" && boxes[4].SelectedIndex == 2, "Changing one slot preserves peers");
        window.PoolCount.SelectedItem = 2;
        Verify(Boxes(window.ExecutorRows).Length == 4 && window.ParallelCount.Items.Count == 2 &&
            (int)window.ParallelCount.SelectedItem == 2, "Shrinking clamps concurrency");
        window.PoolCount.SelectedItem = 6;
        window.ParallelCount.SelectedItem = 3;
        Verify(boxes[11].SelectedItem as string == "Ultra", "Unsaved rows restored after resuming");
        window.Save.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        var saved = store.Read()?.Settings ?? throw new InvalidOperationException("No settings");
        Verify(saved is { AutoSize: true, Automatic: false, ExecutorCount: 6, MaxConcurrent: 3 }
            && saved.Roles[Profile.Slot(2)] == new Choice("gpt-6-luna", "medium")
            && saved.Roles[Profile.Slot(6)] == new Choice("gpt-6.3-astra", "ultra"), "Saving six choices");
        var reopened = new MainWindow(store, Catalog.Fallback());
        Verify(reopened.AutoCount.IsChecked == true && (int)reopened.PoolCount.SelectedItem == 6
            && (int)reopened.ParallelCount.SelectedItem == 3 && !reopened.Save.IsEnabled, "Win32 editor reload");
        reopened.FixedCount.IsChecked = true;
        reopened.PoolCount.SelectedItem = 3;
        reopened.ParallelCount.SelectedItem = 1;
        reopened.Save.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Verify(store.Read()?.Settings is { AutoSize: false, ExecutorCount: 3, MaxConcurrent: 1 }, "Manual saving through editor");
        reopened.Close();
    }

    private static void CheckPool(string root, Profile original, Catalog catalog)
    {
        var home = Directory.CreateDirectory(Path.Combine(root, "Migration case")).FullName;
        var store = new Deployment(home);
        var first = store.Apply(original, catalog, null);
        var state = Path.Combine(home, "skills", "orchestrator", "installation.json");
        File.WriteAllText(state, JsonSerializer.Serialize(new
        {
            Version = 1,
            Settings = new { original.Automatic, original.Roles },
            first.Hashes,
            first.Revision
        }));
        var legacy = store.Read() ?? throw new InvalidOperationException("Missing v1");
        Verify(legacy.Settings.ExecutorCount == 1 && !legacy.Settings.AutoSize && legacy.Settings.MaxConcurrent == 1,
            "Old installs load as one manual executor");

        var pool = legacy.Settings.Resize(6, true, 3);
        Verify(!pool.Automatic && pool.AutoSize && pool.ExecutorCount == 6, "Activation independent from sizing");
        Verify(pool.Plan(1).Length == 1 && pool.Plan(4).Length == 4 && pool.Plan(99).Length == 6, "Adaptive count");
        Verify(pool.Plan(6).Chunk(pool.MaxConcurrent).Select(x => x.Length).SequenceEqual(new[] { 3, 3 }), "Two batches");
        Verify(pool.Plan(6).Select(slot => pool.Roles[slot]).All(choice => choice == original.Roles[1]), "Copy primary choice");
        Reject(() => pool.Resize(0, true, 1), "Reject zero slots");
        Reject(() => pool.Resize(Profile.Limit + 1, false, 1), "Reject oversized pool");
        Reject(() => store.Apply(pool with { MaxConcurrent = 7 }, catalog, legacy), "Reject excessive concurrency");
        Reject(() => store.Apply(pool with { MaxConcurrent = 0 }, catalog, legacy), "Reject zero concurrency");
        pool.Roles[Profile.Slot(2)] = new("gpt-6-luna", "low");
        pool.Roles[Profile.Slot(6)] = new("gpt-6.3-astra", "ultra");

        string PathFor(int n) => Path.Combine(home, "agents", $"orch_executor_{n}.toml");
        File.WriteAllText(PathFor(4), "other owner");
        Reject(() => store.Apply(pool, catalog, legacy), "Foreign numbered file protected");
        Verify(File.ReadAllText(PathFor(4)) == "other owner" && !File.Exists(PathFor(2)), "Preflight before growth");
        File.Delete(PathFor(4));
        var expanded = store.Apply(pool, catalog, legacy);
        var reloaded = store.Read() ?? throw new InvalidOperationException("Missing v2");
        Verify(reloaded.Version == 2 && reloaded.Settings.SameAs(pool), "Six roles and limits reload");
        Verify(expanded.Hashes.Count == 11 && Directory.GetFiles(Path.Combine(home, "agents")).Length == 9,
            "Three support roles and six unique executor files");
        var skillPath = Path.Combine(home, "skills", "orchestrator", "SKILL.md");
        var text = File.ReadAllText(skillPath);
        CheckSkillPolicy(text, pool, "Auto sizing");
        foreach (var index in pool.Plan(6))
        {
            var key = Workflow.Key(index);
            var file = File.ReadAllText(Path.Combine(home, "agents", key + ".toml"));
            var choice = pool.Roles[index];
            Verify(file.Contains($"name = \"{key}\"") && file.Contains($"model = \"{choice.Model}\"")
                && file.Contains($"model_reasoning_effort = \"{choice.Effort}\"")
                && text.Contains($"{key} ({choice.Model}, {choice.Effort})"), "Consistent " + key);
        }
        Verify(text.Contains("Auto") && text.Contains("at most 3 executor") && text.Contains("orch_executor_6")
            && text.Contains("Executors:") && text.Contains("peak") && !text.Contains("at most two workers"), "Pool policy and reporting");
        Verify(text.Contains("overlapping assignment intervals") && text.Contains("Exclude idle threads and readiness probes")
            && text.Contains("peak: unknown/3"), "Open threads alone cannot prove active concurrency");
        var fixedPool = pool.Resize(2, false, 1);
        Verify(Workflow.Render(fixedPool)["skills/orchestrator/SKILL.md"].Contains("peak: unknown/1"),
            "Manual reporting uses the saved parallel limit");
        Verify(fixedPool.Plan(1).Length == 2 && fixedPool.Plan(10).Length == 2, "Manual uses exact count");
        var content = File.ReadAllText(PathFor(6));
        File.AppendAllText(PathFor(6), "# changed");
        Reject(() => store.Apply(fixedPool, catalog, expanded), "Edited executor blocks shrink");
        Verify(File.Exists(PathFor(3)) && store.Read()?.Revision == expanded.Revision, "Failed shrink leaves original pool");
        File.WriteAllText(PathFor(6), content);
        using (File.Open(PathFor(5), FileMode.Open, FileAccess.Read, FileShare.Read))
        {
            var stopped = false;
            try { store.Apply(fixedPool, catalog, expanded); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { stopped = true; }
            Verify(stopped && File.Exists(PathFor(3)) && File.Exists(PathFor(4)) &&
                File.ReadAllText(skillPath) == text && store.Read()?.Revision == expanded.Revision, "Rollback a locked shrink");
        }
        var smaller = store.Apply(fixedPool, catalog, expanded);
        Verify(File.Exists(PathFor(2)) && !File.Exists(PathFor(3)) && !File.Exists(PathFor(6)), "Retired profiles removed");
        Verify(File.ReadAllText(skillPath).Contains("Manual") && !File.ReadAllText(skillPath).Contains("orch_executor_3"), "No retired routes");
        File.WriteAllText(PathFor(5), "not managed");
        store.Remove(smaller);
        Verify(!File.Exists(PathFor(2)) && File.ReadAllText(PathFor(5)) == "not managed", "Uninstall protects unowned slots");
    }
}
