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
    private readonly ComboBox[] models = new ComboBox[4];
    private readonly ComboBox[] efforts = new ComboBox[4];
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
        Scope.ToolTip = System.IO.Path.Combine(store.Home, "agents");
        CatalogText.Text = catalog.FromCache ? $"{catalog.Models.Length} models from Codex" : "Built-in list · check availability";
        var header = Row(38);
        string[] columns = ["Role", "Model", "Reasoning effort"];
        for (var i = 0; i < columns.Length; i++)
            Place(header, i, new TextBlock
            {
                Text = columns[i],
                Foreground = Tone("Soft"),
                FontSize = 12,
                FontWeight = FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center
            });
        for (int i = 0; i < 4; i++) MakeRole(i);
        installed = store.Read();
        ShowProfile(installed?.Settings ?? Profile.Defaults(catalog));
        Closing += AskBeforeClosing;
    }

    private Grid Row(double height)
    {
        var grid = new Grid { Height = height };
        foreach (var weight in new[] { 39, 35, 26 })
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(weight, GridUnitType.Star) });
        if (Rows.Children.Count > 0) Rows.Children.Add(new Border { Height = 1, Background = Tone("Line") });
        Rows.Children.Add(grid);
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
        AutomationProperties.SetAutomationId(picker, $"{Workflow.Keys[i]}_{caption.Replace(' ', '_')}");
        AutomationProperties.SetName(picker, $"{Workflow.Names[i]} {caption}");
        return picker;
    }

    private void MakeRole(int i)
    {
        var row = Row(66);
        var name = new DockPanel { VerticalAlignment = VerticalAlignment.Center, ToolTip = Workflow.Descriptions[i] };
        var symbol = new Path
        {
            Data = Geometry.Parse(Icons[i]),
            StrokeThickness = 1.75,
            Stroke = new SolidColorBrush((Color)ColorConverter.ConvertFromString(Colors[i])),
            StrokeLineJoin = PenLineJoin.Round,
            StrokeStartLineCap = PenLineCap.Round,
            StrokeEndLineCap = PenLineCap.Round
        };
        name.Children.Add(new Border { Child = symbol, Width = 24, Height = 24, Margin = new Thickness(0, 0, 13, 0) });
        var copy = new StackPanel();
        copy.Children.Add(new TextBlock { Text = Workflow.Names[i], FontWeight = FontWeights.SemiBold, FontSize = 15 });
        copy.Children.Add(new TextBlock
        {
            Text = Summaries[i],
            FontSize = 12,
            Foreground = Tone("Soft"),
            Margin = new Thickness(0, 2, 0, 0),
            TextTrimming = TextTrimming.CharacterEllipsis
        });
        name.Children.Add(copy);
        Place(row, 0, name);
        models[i] = Picker(i, "model");
        efforts[i] = Picker(i, "effort");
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
        for (int i = 0; i < models.Length; i++)
        {
            var choice = profile.Roles[i];
            models[i].SelectedItem = catalog.Models.FirstOrDefault(m => m.Id == choice.Model);
            SetEfforts(i, string.IsNullOrWhiteSpace(choice.Effort) ? null : Label(choice.Effort));
        }
        loading = false;
        Changed();
    }

    private void ModeChanged(object sender, RoutedEventArgs e)
    {
        if (ModeHelp is null) return;
        ModeHelp.Text = Automatic.IsChecked == true
            ? "Codex can choose this skill for substantial tasks."
            : "Only use Orchestrator when you explicitly request it.";
        Changed();
    }

    private bool Complete => models.Concat(efforts).All(box => box.SelectedIndex >= 0);

    private Profile Selection()
    {
        if (!Complete) throw new InvalidOperationException("Complete all model and effort choices.");
        return new Profile(Automatic.IsChecked == true, models.Select((box, i) =>
        {
            var model = (Model)box.SelectedItem;
            return new Choice(model.Id, model.Levels[efforts[i].SelectedIndex]);
        }).ToArray());
    }

    private void Changed()
    {
        if (loading) return;
        dirty = !Complete || installed is not null && (installed.Settings.Automatic != Automatic.IsChecked
            || !installed.Settings.Roles.SequenceEqual(Selection().Roles));
        StateText.Text = installed is null ? "Not installed" : dirty ? "Unsaved changes" : "Installed";
        Lamp.Fill = Tone(dirty || installed is null ? "Soft" : "Accent");
        Remove.Visibility = installed is null ? Visibility.Collapsed : Visibility.Visible;
        Copy.IsEnabled = installed is not null;
        Save.Content = installed == null ? "Install agents" : "Apply changes";
        Save.IsEnabled = Complete && (installed is null || dirty);
        Notice.Text = !Complete ? "Choose a supported model and effort for every role."
            : installed == null ? "Installs four personal agents and the Orchestrator skill."
            : dirty ? "Changes apply to new chats after saving." : "Your chat model stays selected in Codex.";
    }

    private void ResetClicked(object sender, RoutedEventArgs e) => ShowProfile(Profile.Defaults(catalog));

    private void Operate(Action action)
    {
        try { action(); }
        catch (Exception ex)
        {
            Log.Event("ERROR", "Editor", ex.GetType().Name);
            MessageBox.Show(this, ex.Message, "Orchestrator", MessageBoxButton.OK, MessageBoxImage.Warning);
        }
    }

    private void ApplyClicked(object sender, RoutedEventArgs e) => Operate(() =>
    {
        installed = store.Apply(Selection(), catalog, installed);
        Log.Event("INFO", "Deployment", "verified roles=4");
        Changed();
        Notice.Text = "Saved. Start a new Codex chat to use these settings.";
    });

    private void RemoveClicked(object sender, RoutedEventArgs e) => Operate(() =>
    {
        if (installed == null || MessageBox.Show(this, "Remove the four Orchestrator agents, their settings and the skill from all projects?",
            "Uninstall Orchestrator", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) return;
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
        if (dirty && MessageBox.Show(this, "Discard your unsaved changes?", "Orchestrator",
            MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) e.Cancel = true;
    }
}
