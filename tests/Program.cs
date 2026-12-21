using System.IO;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Automation.Peers;
using System.Windows.Automation.Provider;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Orchestrator;

internal static partial class Program
{
    private static int passed;
    private static void Verify(bool value, string label)
    {
        if (!value) throw new InvalidOperationException(label);
        Console.WriteLine($"PASS  {label}");
        passed++;
    }

    private static void Reject(Action action, string label)
    {
        try { action(); }
        catch (InvalidOperationException) { Verify(true, label); return; }
        throw new InvalidOperationException($"Unexpected success: {label}");
    }

    [STAThread]
    private static void Main()
    {
        var root = Path.GetFullPath(".artifacts/QA folder " + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(root);
        CheckFirstInstall(root);
        var store = new Deployment(root);
        var catalog = Catalog.Fallback();
        var modelFile = Path.Combine(root, "models_cache.json");
        File.WriteAllText(modelFile, """
        {"models":[
          {"slug":"gpt-6.3-astra","visibility":"list","supported_reasoning_levels":[{"effort":"high"},{"effort":"persistent"}]},
          {"slug":"hidden","visibility":"hide","supported_reasoning_levels":[{"effort":"medium"}]},
          {"slug":"bad input","visibility":"list","supported_reasoning_levels":[{"effort":"high"}]}
        ]}
        """);
        var detected = Catalog.Read(store);
        Verify(detected.FromCache && detected.Models.Length == 1, "Filter hidden and malformed entries");
        Verify(detected.Models[0].Levels.SequenceEqual(new[] { "high" }), "Exclude session modes");
        File.WriteAllText(modelFile, "{");
        Verify(!Catalog.Read(store).FromCache, "Malformed cache falls back");
        var defaults = Profile.Defaults(catalog);
        CheckPool(root, defaults, catalog);
        Verify(defaults.Roles.Length == 4 && defaults.Roles.All(role => role.Effort == "high"), "All four roles default to High");
        Verify(store.Read() is null, "Unconfigured home");
        var outsider = Path.Combine(root, "config.toml");
        File.WriteAllText(outsider, "# preserve me\r\n");
        var existing = Path.Combine(root, "agents", "orchestrator.toml");
        Directory.CreateDirectory(Path.GetDirectoryName(existing) ?? root);
        File.WriteAllText(existing, "personal");
        Reject(() => store.Apply(defaults, catalog, null), "Unowned files block deployment");
        Verify(File.ReadAllText(existing) == "personal", "Conflict is non-destructive");
        File.Delete(existing);
        var receipt = store.Apply(defaults, catalog, null);
        Verify(File.ReadAllText(existing).Contains("name = \"orchestrator\""), "Planner registered by name");
        Verify(Directory.GetFiles(Path.Combine(root, "agents"), "*.toml").Length == 4, "Four roles");
        var skill = Path.Combine(root, "skills", "orchestrator", "SKILL.md");
        var policy = Path.Combine(root, "skills", "orchestrator", "agents", "openai.yaml");
        Verify(File.ReadAllText(policy).Contains("allow_implicit_invocation: false"), "Explicit activation");
        CheckSkillPolicy(File.ReadAllText(skill), defaults, "Manual");
        var custom = new Profile(true, defaults.Roles.Reverse().ToArray());
        custom.Roles[1] = custom.Roles[1] with { Effort = "medium" };
        var locked = Path.Combine(root, "agents", "orch_executor.toml");
        var plannerBefore = File.ReadAllText(existing);
        using (var handle = File.Open(locked, FileMode.Open, FileAccess.Read, FileShare.Read))
        {
            bool interrupted = false;
            try { store.Apply(custom, catalog, receipt); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { interrupted = true; }
            Verify(interrupted && File.ReadAllText(existing) == plannerBefore && store.Read()?.Revision == receipt.Revision,
                "Locked worker rolls planner back");
        }
        var current = store.Apply(custom, catalog, receipt);
        for (int i = 0; i < 4; i++)
        {
            var text = File.ReadAllText(Path.Combine(root, "agents", Workflow.Keys[i] + ".toml"));
            Verify(text.Contains($"model = \"{custom.Roles[i].Model}\"") &&
                   text.Contains($"model_reasoning_effort = \"{custom.Roles[i].Effort}\""), "Pinned " + Workflow.Keys[i]);
        }
        Verify(store.Read()?.Settings.Roles.SequenceEqual(custom.Roles) == true, "Choices round trip");
        Verify(File.ReadAllText(policy).Contains("allow_implicit_invocation: true"), "Auto mode");
        var automaticSkill = File.ReadAllText(skill);
        CheckSkillPolicy(automaticSkill, custom, "Automatic");
        Verify(automaticSkill == Workflow.Render(custom with { Automatic = false })["skills/orchestrator/SKILL.md"],
            "Activation modes share the same workflow for the same saved roles");
        Reject(() => store.Apply(defaults, catalog, receipt), "Stale editor blocked");
        var bad = Profile.Defaults(catalog);
        bad.Roles[0] = new Choice("bad\ninput", "high");
        Reject(() => store.Apply(bad, catalog, current), "Invalid model blocked");
        bad.Roles[0] = new Choice("gpt-6-luna", "ultra");
        Reject(() => store.Apply(bad, catalog, current), "Unsupported effort blocked");
        var before = File.ReadAllBytes(existing);
        File.AppendAllText(existing, "# edited");
        Reject(() => store.Remove(current), "Removal protects local edits");
        File.WriteAllBytes(existing, before);
        store.Remove(current);
        Verify(!File.Exists(existing) && !File.Exists(skill) && store.Read() is null, "Removal");
        Verify(File.ReadAllText(outsider) == "# preserve me\r\n", "Unrelated settings unchanged");
        var app = new App();
        app.InitializeComponent();
        var uiFolder = Path.Combine(root, "offscreen");
        Directory.CreateDirectory(uiFolder);
        var uiStore = new Deployment(uiFolder);
        var cache = Path.GetFullPath(".artifacts/Published home/models_cache.json");
        if (File.Exists(cache)) File.Copy(cache, Path.Combine(uiFolder, "models_cache.json"));
        var visibleModels = Catalog.Read(uiStore);
        uiStore.Apply(Profile.Defaults(visibleModels).Resize(6, true, 3), visibleModels, null);
        CheckNativeWindow(uiStore, visibleModels);
        var window = new MainWindow(store, catalog);
        Verify(window.Title == "Numera Orchestrator" && typeof(App).Assembly.GetName().Name == window.Title,
            "Editor and binary identity");
        var skillLabel = Workflow.Render(defaults)["skills/orchestrator/agents/openai.yaml"];
        Verify(skillLabel.Contains("display_name: \"Numera Orchestrator\"") && skillLabel.Contains("Use $orchestrator "),
            "Branded skill with compatible invocation");
        window.OtherPage.IsChecked = true;
        var picker = (System.Windows.Controls.ComboBox)window.Rows.Children.OfType<System.Windows.Controls.Grid>().ElementAt(1).Children[1];
        var effort = (System.Windows.Controls.ComboBox)window.Rows.Children.OfType<System.Windows.Controls.Grid>().ElementAt(1).Children[2];
        Verify(window.Manual.IsChecked == true && window.Save.IsEnabled, "Initial state");
        effort.SelectedItem = "Ultra";
        picker.SelectedItem = catalog.Models.First(m => m.Id == "gpt-6-luna");
        Verify(!window.Save.IsEnabled && !effort.Items.Contains("Ultra"), "Effort filter and save guard");
        window.Defaults.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        window.Save.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        Verify(store.Read() is not null && !window.Save.IsEnabled && window.Copy.IsEnabled, "Installed state");
        window.Automatic.IsChecked = true;
        Verify(window.Save.IsEnabled, "Activation change enables apply");
        window.Manual.IsChecked = true;
        Verify(!window.Save.IsEnabled, "Reverting changes clears dirty state");
        CheckPoolEditor(window, store);
        var content = (System.Windows.Controls.Grid)window.Content;
        window.Content = null;
        content.Background = window.Background;
        content.SetValue(System.Windows.Documents.TextElement.ForegroundProperty, window.Foreground);
        content.SetValue(System.Windows.Documents.TextElement.FontFamilyProperty, window.FontFamily);
        content.SetValue(System.Windows.Documents.TextElement.FontSizeProperty, window.FontSize);
        content.UseLayoutRounding = true;
        foreach (var (width, height) in new[] { (900, 685), (790, 575) })
        {
            window.Width = width;
            window.Height = height;
            var size = new Size(width, height);
            content.Measure(size);
            content.Arrange(new Rect(size));
            content.UpdateLayout();
            var image = new RenderTargetBitmap(width, height, 96, 96, PixelFormats.Pbgra32);
            image.Render(content);
            var pixels = new int[width * height];
            image.CopyPixels(pixels, width * 4, 0);
            Verify(pixels.Distinct().Count() > 100, $"Rendered controls at {width}px");
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(image));
            using var file = File.Create($".artifacts/window-{width}.png");
            encoder.Save(file);
        }
        Console.WriteLine($"{passed} checks passed");
    }

    private static void CheckFirstInstall(string root)
    {
        var home = Directory.CreateDirectory(Path.Combine(root, "Fresh user")).FullName;
        var editor = new System.Diagnostics.ProcessStartInfo
        {
            FileName = Path.Combine(AppContext.BaseDirectory, "Numera Orchestrator.exe"),
            UseShellExecute = false,
            CreateNoWindow = true
        };
        editor.ArgumentList.Add("--install-defaults");
        editor.Environment["CODEX_HOME"] = home;
        int Install()
        {
            using var process = System.Diagnostics.Process.Start(editor)
                ?? throw new InvalidOperationException("Could not launch editor.");
            if (!process.WaitForExit(30000))
            {
                process.Kill();
                throw new TimeoutException("The unattended installer did not exit.");
            }
            return process.ExitCode;
        }
        var store = new Deployment(home);
        Verify(Install() == 0, "First install with spaces in executable and home paths");
        var installed = store.Read() ?? throw new InvalidOperationException("Missing installation.");
        Verify(!installed.Settings.Automatic && installed.Settings.ExecutorCount == 1, "Default activation and pool");
        Verify(Install() == 1 && store.Read()?.Revision == installed.Revision, "Protect existing user settings");
    }

    private static void CheckSkillPolicy(string skill, Profile settings, string mode)
    {
        for (int i = 0; i < Workflow.Keys.Length; i++)
            Verify(skill.Contains($"{Workflow.Keys[i]} ({settings.Roles[i].Model}, {settings.Roles[i].Effort})"),
                $"{mode} skill uses saved model and effort for {Workflow.Keys[i]}");

        var prose = Regex.Replace(skill, @"\s+", " ");
        string[] requiredClauses =
        [
            "all four named profiles on every explicit `$orchestrator` invocation, including simple tasks",
            "same policy whenever the skill activates implicitly",
            "Select each exact profile with `agent_type`", "`fork_turns` set to `none`", "Use `task_name` only as a label",
            "saved model and reasoning effort without overrides",
            "missing, unavailable, mismatched, denied, or unknown",
            "Leave any unverified agent idle or close it when supported. Stop as BLOCKED",
            "same-model built-in or generic agent and execution by the parent each count as a substitute",
            "explicitly approve the exact substitute profile or execution method, exact model, reasoning effort, and assigned task",
            "Approval applies only to this invocation", "Silence, previous permission and retries grant no approval",
            "Higher-priority rules and host permissions still apply",
            "For plan-only and read-only requests, keep all roles read-only",
            "executor analyze feasibility or draft the requested result", "reviewer independently validate it",
            "two failed attempts", "one replan and one revised attempt per step",
            "For FIX, allow one bounded correction, rerun checks and spawn a fresh read-only `orch_review` for a new verdict"
        ];
        foreach (var clause in requiredClauses)
            Verify(prose.Contains(clause, StringComparison.Ordinal), $"{mode} skill requires: {clause}");

        string[] startupOrder =
        [
            "Before starting task work, check the current session's advertised agent types for `orchestrator`, `orch_light`, `orch_executor`, and `orch_review`",
            "If verification requires a spawn, send a readiness-only initial message with no task details",
            "wait for release without starting work, using tools, or editing files",
            "Verify the actual selected profile, model and effort against the saved settings using trusted host evidence",
            "Release each assignment, including read-only analysis, only after verification"
        ];
        var position = -1;
        foreach (var step in startupOrder)
        {
            var next = prose.IndexOf(step, StringComparison.Ordinal);
            Verify(next > position, $"{mode} skill startup order: {step}");
            position = next;
        }

        string[] oldBypasses =
        [
            "Prefer each registered", "use a native worker with the exact listed model",
            "answer directly and disclose the skipped roles", "Answer simple questions and trivial edits directly",
            "ask orchestrator for analysis, return the plan and stop", "Pure lookups need source validation but no extra reviewer"
        ];
        foreach (var bypass in oldBypasses)
            Verify(!prose.Contains(bypass, StringComparison.OrdinalIgnoreCase), $"{mode} skill rejects: {bypass}");

        var footerIndex = skill.IndexOf("## Required usage report", StringComparison.Ordinal);
        Verify(footerIndex > skill.IndexOf("## Routing", StringComparison.Ordinal),
            $"{mode} includes the closing report after routing");
        var footer = Regex.Replace(skill[footerIndex..], @"\s+", " ");
        foreach (var rule in new[]
        {
            "every final answer, including BLOCKED, failure, refusal and permission requests",
            "before waiting for a tool-based approval", "Orchestrator: YES | 4/4",
            "Orchestrator: PARTIAL | n/4", "Orchestrator: NO | 0/4",
            "distinct verified named profiles that actually performed assigned work",
            "Readiness, attempted spawns, substitute agents and retries do not increase the count",
            "Never present a missing or unverified profile as used"
        })
            Verify(footer.Contains(rule, StringComparison.Ordinal), $"{mode} usage report: {rule}");
    }

    private static void CheckNativeWindow(Deployment store, Catalog catalog)
    {
        var view = new MainWindow(store, catalog)
        {
            ShowActivated = false,
            ShowInTaskbar = false,
            WindowStartupLocation = WindowStartupLocation.Manual,
            Left = -24000,
            Top = -24000
        };
        view.Show();
        view.Dispatcher.Invoke(() => { }, DispatcherPriority.ApplicationIdle);
        var boxes = Boxes(view.ExecutorRows).Concat(Boxes(view.Rows)).ToArray();
        Verify(boxes.Length == 18 && boxes.All(p => p.Focusable && p.IsTabStop &&
            !string.IsNullOrEmpty(new ComboBoxAutomationPeer(p).GetName())), "All role selectors are labeled and focusable");
        Verify(boxes.Select(System.Windows.Automation.AutomationProperties.GetAutomationId).Distinct().Count() == 18, "Unique automation IDs");
        var picker = boxes[0];
        var toggle = Find<ToggleButton>(picker);
        Verify(toggle.IsHitTestVisible && toggle.ActualWidth > 100, "Pointer target fills picker");
        var parent = new ComboBoxAutomationPeer(picker);
        var expansion = (IExpandCollapseProvider)parent.GetPattern(PatternInterface.ExpandCollapse);
        expansion.Expand();
        view.Dispatcher.Invoke(() => { }, DispatcherPriority.ApplicationIdle);
        var popup = (Popup)picker.Template.FindName("PART_Popup", picker);
        Verify(popup.IsOpen && popup.Child.RenderSize.Height > 50, "Open native model list");
        expansion.Collapse();
        Verify(!picker.IsDropDownOpen, "Close model list");
        var surface = (Grid)view.Content;
        surface.Background = view.Background;
        surface.UpdateLayout();
        var preview = new RenderTargetBitmap((int)surface.ActualWidth, (int)surface.ActualHeight, 96, 96, PixelFormats.Pbgra32);
        preview.Render(surface);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(preview));
        using var output = File.Create(".artifacts/preview.png");
        encoder.Save(output);
        view.Close();
    }

    private static T Find<T>(DependencyObject element) where T : DependencyObject
    {
        var pending = new Queue<DependencyObject>();
        pending.Enqueue(element);
        while (pending.TryDequeue(out var next))
        {
            if (next is T result) return result;
            for (var i = 0; i < VisualTreeHelper.GetChildrenCount(next); i++)
                pending.Enqueue(VisualTreeHelper.GetChild(next, i));
        }
        throw new InvalidOperationException("Control missing.");
    }
}
