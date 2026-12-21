slint::slint! {
    #[style = "fluent-dark"]
    #[edition = "1.19"]
    import { ComboBox, Palette, ScrollView } from "std-widgets.slint";

    export struct RoleRow {
        key: string,
        name: string,
        subtitle: string,
        description: string,
        family: int,
        model-index: int,
        effort-index: int,
        efforts: [string],
    }

    export global TextSupport { pure callback styled(string) -> styled-text; }

    global Theme {
        out property <color> canvas: #15171a;
        out property <color> settings: #1f2226;
        out property <color> table: #1d2024;
        out property <color> footer: #1b1d21;
        out property <color> line: rgb(53,56,62);
        out property <color> text: #f5f6f8;
        out property <color> soft: #aab0b9;
        out property <color> accent: rgb(120,234,196);
        out property <color> accent-ink: rgb(11,42,33);
    }

    component Label inherits Text {
        color: Theme.text;
        vertical-alignment: center;
    }

    component Action inherits Rectangle {
        in property <string> text;
        in property <color> ink: Theme.text;
        in property <color> fill: #292c31;
        in property <bool> enabled: true;
        in property <bool> selected;
        in property <bool> tab;
        in property <bool> radio;
        in property <bool> focus-on-tab: true;
        out property <bool> focused: keys.has-focus;
        in property <length> inset: 16px;
        callback activated();
        callback move-selection();

        public function focus-control() { keys.focus(); }

        min-width: caption.preferred-width + 2 * inset;
        border-radius: tab ? 0px : radio ? 6px : 8px;
        border-width: keys.has-focus && !tab ? 1px : 0px;
        border-color: Theme.accent;
        background: pointer.pressed ? fill.darker(22%) : pointer.has-hover ? fill.brighter(12%) : fill;
        accessible-role: button;
        accessible-label: text;
        accessible-enabled: enabled;
        accessible-item-selectable: tab || radio;
        accessible-item-selected: selected;
        accessible-checkable: radio;
        accessible-checked: radio && selected;
        accessible-action-default => { if (root.enabled) { root.activated(); } }

        keys := FocusScope {
            enabled: root.enabled;
            focus-on-tab-navigation: root.focus-on-tab;
            key-pressed(event) => {
                if (event.text == Key.Space || event.text == Key.Return) {
                    if (!event.repeat) { root.activated(); }
                    return accept;
                }
                if ((root.tab || root.radio) && (event.text == Key.LeftArrow || event.text == Key.RightArrow
                    || event.text == Key.UpArrow || event.text == Key.DownArrow)) {
                    root.move-selection();
                    return accept;
                }
                return reject;
            }
        }

        caption := Label {
            width: parent.width;
            height: parent.height;
            text: root.text;
            color: keys.has-focus && root.tab ? Theme.accent : root.ink;
            font-size: root.tab ? 16px : 14px;
            font-weight: root.tab || !root.radio ? 600 : 400;
            horizontal-alignment: center;
            accessible-role: none;
        }

        if tab && selected: Rectangle {
            y: parent.height - self.height;
            width: parent.width;
            height: 2px;
            background: Theme.accent;
        }

        pointer := TouchArea {
            enabled: root.enabled;
            mouse-cursor: MouseCursor.pointer;
            clicked => { keys.focus(); root.activated(); }
        }
    }

    component SegmentedChoice inherits Rectangle {
        in property <string> label;
        in property <string> first-label: "Manual";
        in property <string> second-label;
        in property <bool> second-selected;
        in property <bool> enabled;
        callback changed(bool);
        height: 39px;
        background: #141619;
        border-radius: 9px;
        accessible-role: radio-group;
        accessible-label: label;

        HorizontalLayout {
            padding: 3px;
            spacing: 4px;
            first := Action {
                radio: true;
                accessible-role: radio-button;
                selected: !root.second-selected;
                focus-on-tab: self.selected;
                enabled: root.enabled;
                horizontal-stretch: 1;
                inset: 10px;
                text: root.first-label;
                fill: self.selected ? #41474f : transparent;
                ink: self.selected ? Theme.text : Theme.soft;
                activated => { root.changed(false); }
                move-selection => { second.focus-control(); root.changed(true); }
            }
            second := Action {
                radio: true;
                accessible-role: radio-button;
                selected: root.second-selected;
                focus-on-tab: self.selected;
                enabled: root.enabled;
                horizontal-stretch: 1;
                inset: 10px;
                text: root.second-label;
                fill: self.selected ? #41474f : transparent;
                ink: self.selected ? Theme.text : Theme.soft;
                activated => { root.changed(true); }
                move-selection => { first.focus-control(); root.changed(false); }
            }
        }
    }

    component Columns inherits Rectangle {
        out property <length> first: self.width * 0.39;
        out property <length> second: self.width * 0.35;
        out property <length> third: self.width - self.first - self.second;
    }

    component Picker inherits ComboBox {
        in property <int> selection;
        height: 39px;
        current-index: selection;
        changed selection => { self.current-index = root.selection; }
    }

    component RoleGlyph inherits Path {
        in property <int> family;
        width: 24px;
        height: 24px;
        viewbox-width: 24;
        viewbox-height: 24;
        stroke-width: 1.75px;
        stroke: family == 0 ? Theme.accent : family == 1 ? #94bdfb : family == 2 ? #f2c785 : #c5abff;
        commands: family == 0 ? "M5,5 H19 V19 H5 Z M9,9 H15 M9,13 H13" :
            family == 1 ? "M8,6 L2,12 8,18 M16,6 L22,12 16,18 M14,4 L10,20" :
            family == 2 ? "M14,2 L4,14 H11 L10,22 20,9 H13 Z" :
            "M12,2 L21,6 V11 Q20,18 12,22 Q4,18 3,11 V6 Z M8,12 L11,15 16,9";
    }

    component RoleTable inherits Rectangle {
        in property <string> heading;
        in property <[RoleRow]> rows;
        in property <[string]> models;
        in property <length> row-height;
        in property <bool> enabled;
        callback model-changed(string, int);
        callback effort-changed(string, int);

        height: 40px + rows.length * row-height;
        background: Theme.table;
        border-width: 1px;
        border-color: Theme.line;
        border-radius: 12px;

        VerticalLayout {
            padding-left: 19px;
            padding-right: 19px;
            padding-top: 1px;
            padding-bottom: 1px;
            Columns {
                height: 38px;
                Label { x: 0; height: parent.height; text: root.heading; color: Theme.soft; font-size: 12px; font-weight: 600; }
                Label { x: parent.first; height: parent.height; text: "Model"; color: Theme.soft; font-size: 12px; font-weight: 600; }
                Label { x: parent.first + parent.second; height: parent.height; text: "Reasoning effort"; color: Theme.soft; font-size: 12px; font-weight: 600; }
            }

            for row in root.rows: Columns {
                height: root.row-height;
                Rectangle { y: 0; height: 1px; background: Theme.line; }
                RoleGlyph { x: 0; family: row.family; }
                VerticalLayout {
                    x: 37px;
                    width: parent.first - 52px;
                    alignment: center;
                    spacing: 3px;
                    accessible-role: groupbox;
                    accessible-description: row.description;
                    Label {
                        text: row.name; font-weight: 600; overflow: elide;
                        Tooltip { text: TextSupport.styled(row.description); }
                    }
                    Label { text: row.subtitle; color: Theme.soft; font-size: 12px; overflow: elide; }
                }
                model-picker := Picker {
                    x: parent.first;
                    width: parent.second - 15px;
                    enabled: root.enabled;
                    model: root.models;
                    selection: row.model-index;
                    accessible-label: row.name + " model";
                    accessible-id: row.key + "_model";
                    Tooltip { text: @markdown("Select model"); }
                    selected(_) => { root.model-changed(row.key, self.current-index); }
                    changed has-focus => { if (self.has-focus) { self.ensure-visible(ScrollBehavior.instant); } }
                }
                effort-picker := Picker {
                    x: parent.first + parent.second;
                    width: parent.third;
                    enabled: root.enabled;
                    model: row.efforts;
                    selection: row.effort-index;
                    accessible-label: row.name + " effort";
                    accessible-id: row.key + "_effort";
                    Tooltip { text: @markdown("Select effort"); }
                    selected(_) => { root.effort-changed(row.key, self.current-index); }
                    changed has-focus => { if (self.has-focus) { self.ensure-visible(ScrollBehavior.instant); } }
                }
            }
        }
    }

    component DecisionSheet inherits Rectangle {
        in property <string> title;
        in property <string> message;
        in property <string> positive-label;
        callback accepted();
        callback dismissed();
        background: #0009;

        TouchArea { }
        Rectangle {
            width: min(460px, parent.width - 64px);
            height: form.preferred-height;
            border-radius: 12px;
            border-width: 1px;
            border-color: Theme.line;
            background: Theme.settings;
            accessible-role: groupbox;
            accessible-label: root.title;

            FocusScope {
                focus-on-tab-navigation: false;
                capture-key-pressed(event) => {
                    if (event.text == Key.Escape) { root.dismissed(); return accept; }
                    if (event.text == Key.Tab || event.text == Key.Backtab) {
                        if (root.positive-label == "") { dismiss.focus-control(); }
                        else if (root.focus-on-confirm) { dismiss.focus-control(); }
                        else { confirm.focus-control(); }
                        return accept;
                    }
                    return reject;
                }

                form := VerticalLayout {
                    padding: 24px;
                    spacing: 12px;
                    Label { text: root.title; font-size: 18px; font-weight: 600; }
                    ScrollView {
                        height: min(message-label.preferred-height, 180px);
                        content-width: self.visible-width;
                        horizontal-scrollbar-policy: always-off;
                        VerticalLayout {
                            message-label := Label { text: root.message; color: Theme.soft; wrap: word-wrap; }
                        }
                    }
                    HorizontalLayout {
                        alignment: end;
                        spacing: 12px;
                        dismiss := Action {
                            height: 38px;
                            text: root.positive-label == "" ? "OK" : "Cancel";
                            activated => { root.dismissed(); }
                        }
                        confirm := Action {
                            height: root.positive-label == "" ? 0px : 38px;
                            visible: root.positive-label != "";
                            enabled: self.visible;
                            fill: Theme.accent;
                            ink: Theme.accent-ink;
                            text: root.positive-label;
                            activated => { root.accepted(); }
                        }
                    }
                }
            }
        }
        private property <bool> focus-on-confirm: confirm.focused;
        init => { dismiss.focus-control(); }
    }

    export component EditorWindow inherits Window {
        in property <[string]> models;
        in property <[string]> parallel-counts;
        in property <[RoleRow]> executors;
        in property <[RoleRow]> other-roles;
        in property <int> executor-count: 1;
        in property <int> max-parallel: 1;
        in property <bool> auto-size;
        in property <bool> automatic;
        in property <bool> installed;
        in property <int> installed-role-count;
        in property <bool> dirty;
        in property <bool> can-apply;
        in property <string> notice;
        in property <string> catalog-text;
        in property <string> agents-path;
        in property <string> invocation;
        in-out property <bool> confirm-discard;
        in-out property <string> error-message;

        callback select-model(string, int);
        callback select-effort(string, int);
        callback change-count(int);
        callback change-parallel(int);
        callback change-sizing(bool);
        callback change-activation(bool);
        callback reset();
        callback apply();
        callback copy-prompt();
        callback uninstall();
        callback discard();

        title: "Numera Orchestrator";
        icon: @image-url("../../assets/window.png");
        preferred-width: 904px;
        preferred-height: 761px;
        min-width: 754px;
        min-height: 481px;
        default-font-family: "Segoe UI";
        default-font-size: 14px;
        background: Theme.canvas;

        private property <bool> other-tab;
        private property <bool> confirm-uninstall;
        private property <bool> modal: confirm-uninstall || confirm-discard || error-message != "";
        private property <[string]> counts: ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"];
        private property <string> count-label: auto-size ? "Maximum executors" : "Number of executors";
        private property <string> size-description: auto-size ? (executor-count == 1 ? "Auto is limited to one executor." :
            "Codex selects 1–" + executor-count + " by task size.") : executor-count == 1 ? "Use exactly 1 executor." :
            "Use exactly " + executor-count + " executors.";
        private property <string> parallel-description: max-parallel == 1 ? "Run one at a time." :
            "Run up to " + max-parallel + " at once for independent work.";

        init => { Palette.color-scheme = ColorScheme.dark; }

        function switch-page(other: bool) {
            root.other-tab = other;
            scroll.content-y = 0px;
        }

        FocusScope {
            focus-on-tab-navigation: false;
            key-pressed(event) => {
                if (event.text == Key.Return && !root.modal && root.can-apply && !event.repeat) {
                    root.apply();
                    return accept;
                }
                return reject;
            }
            VerticalLayout {
                scroll := ScrollView {
                    vertical-stretch: 1;
                    content-width: self.visible-width;
                    horizontal-scrollbar-policy: always-off;
                    VerticalLayout {
                        padding-left: 32px;
                        padding-right: 32px;
                        padding-top: 26px;
                        padding-bottom: 12px;
                        header := HorizontalLayout {
                            spacing: 15px;
                            Image {
                                source: root.icon;
                                width: 44px;
                                height: 44px;
                                image-fit: contain;
                            }
                            VerticalLayout {
                                horizontal-stretch: 1;
                                alignment: center;
                                spacing: 3px;
                                Label { text: "Numera Orchestrator"; font-size: 26px; font-weight: 600; }
                                Label {
                                    text: "Codex Desktop   /   All projects   /   " + (root.automatic ? "Automatic activation" : "Manual activation");
                                    color: Theme.soft;
                                    font-size: 13px;
                                    accessible-description: root.agents-path;
                                    Tooltip { text: TextSupport.styled(root.agents-path); }
                                }
                            }
                            VerticalLayout {
                                alignment: center;
                                spacing: 4px;
                                HorizontalLayout {
                                    alignment: end;
                                    spacing: 8px;
                                    Rectangle {
                                        width: 8px;
                                        height: 8px;
                                        border-radius: 4px;
                                        background: root.installed && !root.dirty ? Theme.accent : Theme.soft;
                                    }
                                    Label {
                                        text: !root.installed ? "Not installed" : root.dirty ? "Unsaved changes" : "Installed";
                                        font-size: 13px;
                                        font-weight: 600;
                                        accessible-live-region: polite;
                                    }
                                }
                                Label { text: root.catalog-text; color: Theme.soft; font-size: 12px; horizontal-alignment: right; }
                            }
                        }
                        Rectangle { height: 16px; }
                        HorizontalLayout {
                            height: 39px;
                            HorizontalLayout {
                                spacing: 26px;
                                accessible-role: tab-list;
                                accessible-label: "Settings pages";
                                executors-tab := Action {
                                    tab: true; inset: 2px; text: "Executors";
                                    accessible-role: tab;
                                    fill: transparent;
                                    ink: self.selected ? Theme.text : Theme.soft;
                                    selected: !root.other-tab;
                                    focus-on-tab: self.selected;
                                    enabled: !root.modal;
                                    activated => { root.switch-page(false); }
                                    move-selection => { root.switch-page(true); other-roles-tab.focus-control(); }
                                }
                                other-roles-tab := Action {
                                    tab: true; inset: 2px; text: "Other roles & activation";
                                    accessible-role: tab;
                                    fill: transparent;
                                    ink: self.selected ? Theme.text : Theme.soft;
                                    selected: root.other-tab;
                                    focus-on-tab: self.selected;
                                    enabled: !root.modal;
                                    activated => { root.switch-page(true); }
                                    move-selection => { root.switch-page(false); executors-tab.focus-control(); }
                                }
                            }
                            Rectangle { horizontal-stretch: 1; }
                            Action {
                                text: "Reset to defaults"; ink: Theme.accent; fill: transparent; inset: 10px;
                                enabled: !root.modal;
                                activated => { root.reset(); }
                            }
                        }
                        Rectangle { height: 1px; background: Theme.line; }
                        Rectangle { height: 16px; }
                        if !root.other-tab: VerticalLayout {
                            spacing: 14px;
                            accessible-role: tab-panel;
                            accessible-label: "Executors";
                            Rectangle {
                                height: 120px;
                                background: Theme.settings;
                                border-radius: 12px;
                                VerticalLayout {
                                    padding-top: 14px;
                                    padding-bottom: 14px;
                                    padding-left: 18px;
                                    padding-right: 18px;
                                    spacing: 10px;
                                    Columns {
                                        height: 65px;
                                        VerticalLayout {
                                            x: 0; width: parent.first - 15px;
                                            spacing: 7px;
                                            Label { text: "Executor count"; font-weight: 600; }
                                            SegmentedChoice {
                                                label: "Executor count";
                                                second-label: "Auto";
                                                second-selected: root.auto-size;
                                                enabled: !root.modal;
                                                changed(value) => { root.change-sizing(value); }
                                            }
                                        }
                                        VerticalLayout {
                                            x: parent.first; width: parent.second - 15px;
                                            spacing: 7px;
                                            Label { text: root.count-label; font-weight: 600; }
                                            Picker {
                                                model: root.counts;
                                                selection: root.executor-count - 1;
                                                enabled: !root.modal;
                                                accessible-id: "PoolCount";
                                                accessible-label: root.count-label;
                                                selected(_) => { root.change-count(self.current-index + 1); }
                                            }
                                        }
                                        VerticalLayout {
                                            x: parent.first + parent.second; width: parent.third;
                                            spacing: 7px;
                                            Label { text: "Max parallel"; font-weight: 600; }
                                            Picker {
                                                model: root.parallel-counts;
                                                selection: root.max-parallel - 1;
                                                enabled: !root.modal;
                                                accessible-id: "ParallelCount";
                                                accessible-label: "Maximum concurrent executors";
                                                accessible-description: "Codex may have fewer slots available. Dependent steps run in order.";
                                                Tooltip { text: @markdown("Codex may have fewer slots available. Dependent steps run in order."); }
                                                selected(_) => { root.change-parallel(self.current-index + 1); }
                                            }
                                        }
                                    }
                                    Label {
                                        text: root.size-description + " " + root.parallel-description + " Codex limits still apply.";
                                        font-size: 13px;
                                        color: Theme.soft;
                                        wrap: word-wrap;
                                        accessible-live-region: polite;
                                    }
                                }
                            }
                            RoleTable {
                                heading: "Profile";
                                rows: root.executors;
                                models: root.models;
                                enabled: !root.modal;
                                row-height: 56px;
                                model-changed(key, index) => { root.select-model(key, index); }
                                effort-changed(key, index) => { root.select-effort(key, index); }
                            }
                        }
                        if root.other-tab: VerticalLayout {
                            spacing: 14px;
                            accessible-role: tab-panel;
                            accessible-label: "Other roles & activation";
                            Rectangle {
                                height: 73px;
                                background: Theme.settings;
                                border-radius: 12px;
                                HorizontalLayout {
                                    padding: 14px;
                                    padding-left: 18px;
                                    padding-right: 18px;
                                    spacing: 16px;
                                    VerticalLayout {
                                        horizontal-stretch: 1;
                                        alignment: center;
                                        spacing: 3px;
                                        Label { text: "Skill activation"; font-size: 15px; font-weight: 600; }
                                        Label {
                                            text: root.automatic ? "Codex can choose this skill for substantial tasks." :
                                                "Only use Numera Orchestrator when you explicitly request it.";
                                            color: Theme.soft; font-size: 13px; wrap: word-wrap;
                                            accessible-live-region: polite;
                                        }
                                    }
                                    SegmentedChoice {
                                        width: 206px;
                                        label: "Skill activation";
                                        second-label: "Automatic";
                                        second-selected: root.automatic;
                                        enabled: !root.modal;
                                        changed(value) => { root.change-activation(value); }
                                    }
                                }
                            }
                            RoleTable {
                                heading: "Role";
                                rows: root.other-roles;
                                models: root.models;
                                enabled: !root.modal;
                                row-height: 67px;
                                model-changed(key, index) => { root.select-model(key, index); }
                                effort-changed(key, index) => { root.select-effort(key, index); }
                            }
                        }
                    }
                }
                Rectangle {
                    min-height: 74px;
                    background: Theme.footer;
                    Rectangle { y: 0; height: 1px; background: Theme.line; }
                    HorizontalLayout {
                        padding-left: 32px; padding-right: 32px;
                        padding-top: 16px; padding-bottom: 16px;
                        spacing: 12px;
                        if root.installed: Action {
                            height: 41px;
                            text: "Uninstall"; ink: Theme.soft; fill: transparent; inset: 5px;
                            enabled: !root.modal;
                            activated => { root.confirm-uninstall = true; }
                        }
                        Label {
                            horizontal-stretch: 1;
                            text: root.notice != "" ? root.notice : root.installed && root.invocation != "" ? "Use " + root.invocation + " in a new Codex chat." : "";
                            color: Theme.soft;
                            font-size: 13px;
                            wrap: word-wrap;
                            accessible-live-region: polite;
                        }
                        Action {
                            height: 41px;
                            text: "Copy prompt";
                            enabled: root.installed && !root.modal;
                            ink: root.installed ? Theme.text : Theme.soft;
                            accessible-description: "Copy a starter prompt for a new Codex chat";
                            Tooltip { text: @markdown("Copy a starter prompt for a new Codex chat"); }
                            activated => { root.copy-prompt(); }
                        }
                        Action {
                            height: 41px; min-width: 136px;
                            text: root.installed ? "Apply changes" : "Install agents";
                            fill: root.can-apply ? Theme.accent : #4e8e7c;
                            ink: Theme.accent-ink;
                            enabled: root.can-apply && !root.modal;
                            accessible-id: "Apply";
                            activated => { root.apply(); }
                        }
                    }
                }
            }
        }

        if root.modal: DecisionSheet {
            title: root.confirm-uninstall && root.error-message == "" ? "Uninstall Numera Orchestrator" : "Numera Orchestrator";
            message: root.error-message != "" ? root.error-message : root.confirm-discard ? "Discard your unsaved changes?" :
                "Remove all " + root.installed-role-count + " Numera Orchestrator agents, their settings and the skill from all projects?";
            positive-label: root.error-message != "" ? "" : root.confirm-discard ? "Discard changes" : "Uninstall";
            dismissed => {
                if (root.error-message != "") { root.error-message = ""; }
                else if (root.confirm-discard) { root.confirm-discard = false; }
                else { root.confirm-uninstall = false; }
                if (!root.modal) {
                    if (root.other-tab) { other-roles-tab.focus-control(); }
                    else { executors-tab.focus-control(); }
                }
            }
            accepted => {
                if (root.confirm-discard) { root.confirm-discard = false; root.discard(); }
                else { root.confirm-uninstall = false; root.uninstall(); }
            }
        }
    }
}
