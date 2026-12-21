using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Shapes;

namespace Orchestrator;

public partial class MainWindow : Window
{
    private readonly Catalog catalog;
    private readonly Deployment store;
    private readonly List<ComboBox> models = [];
    private readonly List<ComboBox> efforts = [];
    private readonly List<FrameworkElement> extraRows = [];
    private Receipt? installed;
    private bool loading = true;
    private bool dirty;
    private static readonly string[] Summaries =
        ["Design and recovery", "Code and focused tests", "Lookups and small edits", "Independent verification"];
    private static readonly string[] Icons =
    [
        "M5,5 H19 V19 H5 Z M9,9 H15 M9,13 H13",
        "M8,6 L2,12 8,18 M16,6 L22,12 16,18 M14,4 L10,20",
        "M14,2 L4,14 H11 L10,22 20,9 H13 Z",
        "M12,2 L21,6 V11 Q20,18 12,22 Q4,18 3,11 V6 Z M8,12 L11,15 16,9"
    ];
    private static readonly string[] Colors = ["#7EE5C2", "#94BDFB", "#F2C785", "#C5ABFF"];
    private static string Label(string level) => level == "xhigh" ? "Extra high" : char.ToUpperInvariant(level[0]) + level[1..];
    private Brush Tone(string key) => (Brush)FindResource(key);

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, ref int value, int size);

    private void OnSourceInitialized(object sender, EventArgs e)
    {
        int enable = 1;
        _ = DwmSetWindowAttribute(new WindowInteropHelper(this).Handle, 20, ref enable, sizeof(int));
    }

    internal MainWindow(Deployment store, Catalog catalog)
    {
        this.store = store;
        this.catalog = catalog;
        InitializeComponent();
        Height = Math.Min(Height, SystemParameters.WorkArea.Height);
        ExecutorPage.IsChecked = true;
        PoolCount.ItemsSource = Enumerable.Range(1, Profile.Limit);
        Scope.ToolTip = System.IO.Path.Combine(store.Home, "agents");
        CatalogText.Text = catalog.FromCache ? $"{catalog.Models.Length} models from Codex" : "Built-in list · check availability";
        AddHeader(Rows, "Role");
        AddHeader(ExecutorRows, "Profile");
        for (int i = 0; i < 4; i++) MakeRole(i);
        installed = store.Read();
        ShowProfile(installed?.Settings ?? Profile.Defaults(catalog));
        Closing += AskBeforeClosing;
    }

    private void AddHeader(StackPanel container, string first)
    {
        var header = Row(container, 38);
        string[] columns = [first, "Model", "Reasoning effort"];
        for (var i = 0; i < columns.Length; i++)
            Place(header, i, new TextBlock
            {
                Text = columns[i],
                Foreground = Tone("Soft"),
                FontSize = 12,
                FontWeight = FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center
            });
    }

    private Grid Row(StackPanel container, double height)
    {
        var grid = new Grid { Height = height };
        foreach (var weight in new[] { 39, 35, 26 })
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(weight, GridUnitType.Star) });
        if (container.Children.Count > 0) container.Children.Add(new Border { Height = 1, Background = Tone("Line") });
        container.Children.Add(grid);
        return grid;
    }

    private static void Place(Grid grid, int index, FrameworkElement element)
    {
        if (index < 2) element.Margin = new Thickness(0, 0, 15, 0);
        Grid.SetColumn(element, index);
        grid.Children.Add(element);
    }

    private static ComboBox Picker(int i, string caption)
    {
        var picker = new ComboBox { Tag = $"Select {caption}", ToolTip = $"Select {caption}" };
        AutomationProperties.SetAutomationId(picker, $"{Workflow.Key(i)}_{caption.Replace(' ', '_')}");
        AutomationProperties.SetName(picker, $"{Workflow.Name(i)} {caption}");
        return picker;
    }

    private void MakeRole(int i)
    {
        int family = i < 4 ? i : 1;
        var row = Row(family == 1 ? ExecutorRows : Rows, family == 1 ? 55 : 66);
        if (i >= 4)
        {
            extraRows.Add((FrameworkElement)ExecutorRows.Children[ExecutorRows.Children.Count - 2]);
            extraRows.Add(row);
        }
        var name = new DockPanel { VerticalAlignment = VerticalAlignment.Center, ToolTip = Workflow.Descriptions[family] };
        var symbol = new Path
        {
            Data = Geometry.Parse(Icons[family]),
            StrokeThickness = 1.75,
            Stroke = new SolidColorBrush((Color)ColorConverter.ConvertFromString(Colors[family])),
            StrokeLineJoin = PenLineJoin.Round,
            StrokeStartLineCap = PenLineCap.Round,
            StrokeEndLineCap = PenLineCap.Round
        };
        name.Children.Add(new Border { Child = symbol, Width = 24, Height = 24, Margin = new Thickness(0, 0, 13, 0) });
        var copy = new StackPanel();
        copy.Children.Add(new TextBlock { Text = Workflow.Name(i), FontWeight = FontWeights.SemiBold, FontSize = 14 });
        copy.Children.Add(new TextBlock
        {
            Text = family == 1 ? Workflow.Key(i) : Summaries[i],
            FontSize = 12,
            Foreground = Tone("Soft"),
            Margin = new Thickness(0, 2, 0, 0),
            TextTrimming = TextTrimming.CharacterEllipsis
        });
        name.Children.Add(copy);
        Place(row, 0, name);
        models.Add(Picker(i, "model"));
        efforts.Add(Picker(i, "effort"));
        models[i].ItemsSource = catalog.Models;
        models[i].SelectionChanged += (_, _) =>
        {
            if (loading) return;
            var prior = efforts[i].SelectedItem as string;
            SetEfforts(i, prior);
            Changed();
        };
        efforts[i].SelectionChanged += (_, _) => Changed();
        Place(row, 1, models[i]);
        Place(row, 2, efforts[i]);
    }

    private void SetEfforts(int i, string? selected)
    {
        var options = (models[i].SelectedItem as Model)?.Levels.Select(Label).ToArray() ?? [];
        efforts[i].ItemsSource = options;
        efforts[i].SelectedIndex = selected is null ? -1 : Array.IndexOf(options, selected);
    }

    private void ShowProfile(Profile profile)
    {
        loading = true;
        Manual.IsChecked = !profile.Automatic;
        Automatic.IsChecked = profile.Automatic;
        FixedCount.IsChecked = !profile.AutoSize;
        AutoCount.IsChecked = profile.AutoSize;
        PoolCount.SelectedItem = profile.ExecutorCount;
        ResizeRows(profile.ExecutorCount, profile.MaxConcurrent);
        for (int i = 0; i < models.Count; i++)
        {
            var choice = i < profile.Roles.Length ? profile.Roles[i] : profile.Roles[1];
            models[i].SelectedItem = catalog.Models.FirstOrDefault(m => m.Id == choice.Model);
            SetEfforts(i, string.IsNullOrWhiteSpace(choice.Effort) ? null : Label(choice.Effort));
        }
        loading = false;
        Changed();
    }

    private void PageChanged(object sender, RoutedEventArgs e)
    {
        PoolPanel.Visibility = ExecutorPage.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
        OtherPanel.Visibility = ExecutorPage.IsChecked == true ? Visibility.Collapsed : Visibility.Visible;
    }

    private void ResizeRows(int count, int cap)
    {
        while (models.Count < count + 3)
        {
            int i = models.Count;
            MakeRole(i);
            models[i].SelectedItem = models[1].SelectedItem;
            SetEfforts(i, efforts[1].SelectedItem as string);
        }
        for (int i = 0; i < extraRows.Count; i++)
            extraRows[i].Visibility = i / 2 < count - 1 ? Visibility.Visible : Visibility.Collapsed;
        ParallelCount.ItemsSource = Enumerable.Range(1, count);
        ParallelCount.SelectedItem = Math.Clamp(cap, 1, count);
    }

    private void PoolChanged(object sender, RoutedEventArgs e)
    {
        if (loading || PoolCount.SelectedItem is not int count) return;
        if (sender == PoolCount)
        {
            loading = true;
            ResizeRows(count, ParallelCount.SelectedItem as int? ?? 1);
            loading = false;
        }
        Changed();
    }

    private void ModeChanged(object sender, RoutedEventArgs e)
    {
        if (ModeHelp is null) return;
        ModeHelp.Text = Automatic.IsChecked == true
            ? "Codex can choose this skill for substantial tasks."
            : "Only use Numera Orchestrator when you explicitly request it.";
        Changed();
    }

    private int Count => PoolCount.SelectedIndex + 1;
    private int Cap => ParallelCount.SelectedIndex + 1;
    private int Missing => Enumerable.Range(0, Count + 3).FirstOrDefault(
        i => models[i].SelectedIndex < 0 || efforts[i].SelectedIndex < 0, -1);
    private bool Complete => Count > 0 && Cap > 0 && Cap <= Count && Missing < 0;

    private Profile Selection()
    {
        if (!Complete) throw new InvalidOperationException("Complete all model and effort choices.");
        return new Profile(Automatic.IsChecked == true, models.Take(Count + 3).Select((box, i) =>
        {
            var model = (Model)box.SelectedItem;
            return new Choice(model.Id, model.Levels[efforts[i].SelectedIndex]);
        }).ToArray(), AutoCount.IsChecked == true, Cap);
    }

    private void Changed()
    {
        if (loading) return;
        var auto = AutoCount.IsChecked == true;
        Scope.Text = "Codex Desktop   /   All projects   /   " +
            (Automatic.IsChecked == true ? "Automatic activation" : "Manual activation");
        CountLabel.Text = auto ? "Maximum executors" : "Number of executors";
        var size = auto ? $"Codex selects 1–{Count} by task size." : $"Use exactly {Count} executor{(Count == 1 ? "" : "s")}.";
        if (auto && Count == 1) size = "Auto is limited to one executor.";
        PoolHelp.Text = $"{size} " + (Cap == 1 ? "Run one at a time." :
            $"Run up to {Cap} at once for independent work.") + " Codex limits still apply.";
        dirty = !Complete || !Selection().SameAs(installed?.Settings ?? Profile.Defaults(catalog));
        StateText.Text = installed is null ? "Not installed" : dirty ? "Unsaved changes" : "Installed";
        Lamp.Fill = Tone(dirty || installed is null ? "Soft" : "Accent");
        Remove.Visibility = installed is null ? Visibility.Collapsed : Visibility.Visible;
        Copy.IsEnabled = installed is not null;
        Save.Content = installed == null ? "Install agents" : "Apply changes";
        Save.IsEnabled = Complete && (installed is null || dirty);
        Notice.Text = !Complete ? (Missing >= 0 ? $"Choose a model and effort for {Workflow.Name(Missing)}." : "Select a parallel limit.")
            : installed == null ? $"Installs {Count + 3} personal agents and the Numera Orchestrator skill."
            : Count < installed.Settings.ExecutorCount ? $"Saving retires {installed.Settings.ExecutorCount - Count} executor profile(s)."
            : dirty ? "Changes apply to new chats after saving." : "Use $orchestrator in a new Codex chat.";
    }

    private void ResetClicked(object sender, RoutedEventArgs e) => ShowProfile(Profile.Defaults(catalog));

    private void Operate(Action action)
    {
        try { action(); }
        catch (Exception ex)
        {
            Log.Event("ERROR", "Editor", ex.GetType().Name);
            MessageBox.Show(this, ex.Message, "Numera Orchestrator", MessageBoxButton.OK, MessageBoxImage.Warning);
        }
    }

    private void ApplyClicked(object sender, RoutedEventArgs e) => Operate(() =>
    {
        installed = store.Apply(Selection(), catalog, installed);
        Log.Event("INFO", "Deployment", $"verified executors={Count} maxParallel={Cap}");
        Changed();
        Notice.Text = "Saved. Start a new Codex chat to use these settings.";
    });

    private void RemoveClicked(object sender, RoutedEventArgs e) => Operate(() =>
    {
        if (installed == null || MessageBox.Show(this, $"Remove all {installed.Settings.Roles.Length} Numera Orchestrator agents, their settings and the skill from all projects?",
            "Uninstall Numera Orchestrator", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) return;
        store.Remove(installed);
        installed = null;
        Log.Event("INFO", "Deployment", "removed");
        ShowProfile(Profile.Defaults(catalog));
    });

    private void CopyClicked(object sender, RoutedEventArgs e) => Operate(() =>
    {
        Clipboard.SetText("Use $orchestrator and its named agents to complete this task: ");
        Notice.Text = "Prompt copied. Paste it in Codex and add your task.";
    });

    private void AskBeforeClosing(object? sender, CancelEventArgs e)
    {
        if (dirty && MessageBox.Show(this, "Discard your unsaved changes?", "Numera Orchestrator",
            MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) e.Cancel = true;
    }
}
