use std::{cell::RefCell, rc::Rc};

use slint::{CloseRequestResponse, ComponentHandle, Model as _, ModelRc, SharedString, VecModel};

use crate::{
    log_event,
    model::{Catalog, LIMIT, Profile},
    storage::{Receipt, Store},
    workflow,
};

include!("editor.rs");

const INVOCATION: &str = "$orchestrator";
const SUMMARIES: [&str; 4] = [
    "Design and recovery",
    "Code and focused tests",
    "Lookups and small edits",
    "Independent verification",
];
const DESCRIPTIONS: [&str; 4] = [
    "Plan the work and revise the plan if execution stalls. Use with the Numera Orchestrator skill.",
    "Implement a bounded change or assess feasibility within the assigned scope.",
    "Gather evidence or handle a routine, low-risk task.",
    "Independently review the result and its supporting evidence.",
];

pub fn run(store: Store, catalog: Catalog) -> Result<(), String> {
    create_window(store, catalog)?
        .run()
        .map_err(|error| error.to_string())
}

fn create_window(store: Store, catalog: Catalog) -> Result<EditorWindow, String> {
    let installed = store.read()?;
    let defaults = Profile::defaults(&catalog);
    let draft = Draft::new(installed.as_ref().map_or(&defaults, |r| &r.settings));
    let state = Editor {
        store,
        catalog,
        installed,
        defaults,
        draft,
        executors: Rc::new(VecModel::default()),
        other_roles: Rc::new(VecModel::default()),
    };
    let ui = EditorWindow::new().map_err(|error| error.to_string())?;
    ui.global::<TextSupport>()
        .on_styled(|s| slint::StyledText::from_plain_text(s.as_str()));
    ui.set_models(strings(
        state.catalog.models.iter().map(|model| model.label()),
    ));
    ui.set_executors(ModelRc::from(state.executors.clone()));
    ui.set_other_roles(ModelRc::from(state.other_roles.clone()));
    ui.set_agents_path(
        state
            .store
            .home
            .join("agents")
            .to_string_lossy()
            .as_ref()
            .into(),
    );
    ui.set_catalog_text(if state.catalog.from_cache {
        format!("{} models from Codex", state.catalog.models.len()).into()
    } else {
        "Built-in list · check availability".into()
    });
    ui.set_invocation(INVOCATION.into());
    state.refresh(&ui);
    connect(&ui, state);
    Ok(ui)
}

struct Draft {
    profile: Profile,
    executor_count: usize,
}

impl Draft {
    fn new(profile: &Profile) -> Self {
        Self {
            executor_count: profile.count(),
            profile: profile.clone(),
        }
    }

    fn resize(&mut self, count: usize) {
        if !(1..=LIMIT).contains(&count) {
            return;
        }
        if count + 3 > self.profile.roles.len() {
            let Some(first) = self.profile.roles.get(1).cloned() else {
                return;
            };
            self.profile.roles.resize(count + 3, first);
        }
        self.executor_count = count;
        self.profile.max_concurrent = self.profile.max_concurrent.clamp(1, count);
    }

    fn reset(&mut self, defaults: &Profile) {
        let previous_rows = self.profile.roles.len();
        *self = Self::new(defaults);
        if let Some(first) = self.profile.roles.get(1).cloned() {
            self.profile
                .roles
                .resize(previous_rows.max(defaults.roles.len()), first);
        }
    }

    fn selected(&self) -> Profile {
        let mut selection = self.profile.clone();
        selection.roles.truncate(self.executor_count + 3);
        selection
    }

    fn select_model(&mut self, catalog: &Catalog, key: &str, index: i32) {
        let Some(model) = usize::try_from(index)
            .ok()
            .and_then(|i| catalog.models.get(i))
        else {
            return;
        };
        let Some(role) = self.role_index(key) else {
            return;
        };
        let choice = &mut self.profile.roles[role];
        choice.model.clone_from(&model.id);
        if !model.levels.contains(&choice.effort) {
            choice.effort.clear();
        }
    }

    fn select_effort(&mut self, catalog: &Catalog, key: &str, index: i32) {
        let Some(role) = self.role_index(key) else {
            return;
        };
        let choice = &mut self.profile.roles[role];
        if let Some(effort) = catalog
            .models
            .iter()
            .find(|model| model.id == choice.model)
            .and_then(|model| {
                usize::try_from(index)
                    .ok()
                    .and_then(|i| model.levels.get(i))
            })
        {
            choice.effort.clone_from(effort);
        }
    }

    fn role_index(&self, key: &str) -> Option<usize> {
        (0..self.executor_count + 3).find(|&i| workflow::key(i) == key)
    }
}

struct Editor {
    store: Store,
    catalog: Catalog,
    installed: Option<Receipt>,
    defaults: Profile,
    draft: Draft,
    executors: Rc<VecModel<RoleRow>>,
    other_roles: Rc<VecModel<RoleRow>>,
}

enum Edit {
    Model(SharedString, i32),
    Effort(SharedString, i32),
    Count(i32),
    Parallel(i32),
    Sizing(bool),
    Activation(bool),
    Reset,
    Apply,
    CopyPrompt,
    Uninstall,
}

impl Editor {
    fn handle(&mut self, ui: &EditorWindow, edit: Edit) -> Result<(), String> {
        match edit {
            Edit::Model(key, index) => self.draft.select_model(&self.catalog, &key, index),
            Edit::Effort(key, index) => self.draft.select_effort(&self.catalog, &key, index),
            Edit::Count(count) => {
                if let Ok(count) = usize::try_from(count) {
                    self.draft.resize(count);
                }
            }
            Edit::Parallel(cap) => {
                if let Ok(cap) = usize::try_from(cap)
                    && (1..=self.draft.executor_count).contains(&cap)
                {
                    self.draft.profile.max_concurrent = cap;
                }
            }
            Edit::Sizing(auto) => self.draft.profile.auto_size = auto,
            Edit::Activation(automatic) => self.draft.profile.automatic = automatic,
            Edit::Reset => self.draft.reset(&self.defaults),
            Edit::Apply => {
                let receipt = self.store.apply(
                    &self.draft.selected(),
                    &self.catalog,
                    self.installed.as_ref(),
                )?;
                log_event(
                    "INFO",
                    "Deployment",
                    &format!(
                        "verified executors={} maxParallel={}",
                        receipt.settings.count(),
                        receipt.settings.max_concurrent
                    ),
                );
                self.installed = Some(receipt);
                self.refresh(ui);
                ui.set_notice("Saved. Start a new Codex chat to use these settings.".into());
                return Ok(());
            }
            Edit::CopyPrompt => {
                let prompt =
                    format!("Use {INVOCATION} and its named agents to complete this task: ");
                arboard::Clipboard::new()
                    .and_then(|mut clipboard| clipboard.set_text(prompt))
                    .map_err(|error| error.to_string())?;
                ui.set_notice("Prompt copied. Paste it in Codex and add your task.".into());
                return Ok(());
            }
            Edit::Uninstall => {
                if let Some(receipt) = self.installed.as_ref() {
                    self.store.remove(receipt)?;
                    log_event("INFO", "Deployment", "removed");
                    self.installed = None;
                    self.draft.reset(&self.defaults);
                }
            }
        }
        self.refresh(ui);
        Ok(())
    }

    fn refresh(&self, ui: &EditorWindow) {
        let selection = self.draft.selected();
        let count = self.draft.executor_count;
        let installed = self.installed.as_ref().map(|r| &r.settings);
        let missing = selection.roles.iter().position(|choice| {
            !self
                .catalog
                .models
                .iter()
                .any(|model| model.id == choice.model && model.levels.contains(&choice.effort))
        });
        let complete = selection.validate(&self.catalog).is_ok();
        let dirty = !complete || &selection != installed.unwrap_or(&self.defaults);

        self.refresh_rows(
            &self.executors,
            (0..selection.roles.len()).filter(|i| *i == 1 || *i >= 4),
        );
        self.refresh_rows(&self.other_roles, [0, 2, 3]);
        if ui.get_parallel_counts().row_count() != count {
            ui.set_parallel_counts(strings((1..=count).map(|slot| slot.to_string())));
        }
        ui.set_executor_count(i32::try_from(count).unwrap_or_default());
        ui.set_max_parallel(i32::try_from(selection.max_concurrent).unwrap_or_default());
        ui.set_auto_size(selection.auto_size);
        ui.set_automatic(selection.automatic);
        ui.set_installed(installed.is_some());
        ui.set_installed_role_count(
            installed
                .and_then(|p| i32::try_from(p.roles.len()).ok())
                .unwrap_or_default(),
        );
        ui.set_dirty(dirty);
        ui.set_can_apply(complete && (installed.is_none() || dirty));
        ui.set_notice(if let Some(index) = missing {
            format!("Choose a model and effort for {}.", workflow::name(index)).into()
        } else if !complete {
            "Select a parallel limit.".into()
        } else if let Some(previous) = installed {
            if count < previous.count() {
                format!(
                    "Saving retires {} executor profile(s).",
                    previous.count() - count
                )
                .into()
            } else if dirty {
                "Changes apply to new chats after saving.".into()
            } else {
                SharedString::default()
            }
        } else {
            format!(
                "Installs {} personal agents and the Numera Orchestrator skill.",
                count + 3
            )
            .into()
        });
    }

    fn refresh_rows(&self, model: &VecModel<RoleRow>, indices: impl IntoIterator<Item = usize>) {
        let mut len = 0;
        for (position, index) in indices.into_iter().enumerate() {
            let Some(row) = self.row(index) else { break };
            if let Some(previous) = model.row_data(position) {
                if previous.model_index != row.model_index
                    || previous.effort_index != row.effort_index
                {
                    model.set_row_data(position, row);
                }
            } else {
                model.push(row);
            }
            len += 1;
        }
        while model.row_count() > len {
            model.remove(model.row_count() - 1);
        }
    }

    fn row(&self, index: usize) -> Option<RoleRow> {
        let choice = self.draft.profile.roles.get(index)?;
        let family = if index < 4 { index } else { 1 };
        let key = workflow::key(index);
        let (model_index, effort_index, efforts) = self
            .catalog
            .models
            .iter()
            .enumerate()
            .find(|(_, model)| model.id == choice.model)
            .map_or((-1, -1, ModelRc::default()), |(i, model)| {
                let effort_index = model
                    .levels
                    .iter()
                    .position(|level| level == &choice.effort)
                    .and_then(|i| i32::try_from(i).ok())
                    .unwrap_or(-1);
                (
                    i32::try_from(i).unwrap_or(-1),
                    effort_index,
                    strings(model.levels.iter().map(|level| effort_label(level))),
                )
            });
        Some(RoleRow {
            name: workflow::name(index).into(),
            subtitle: if family == 1 {
                key.as_str().into()
            } else {
                SUMMARIES[family].into()
            },
            key: key.into(),
            description: DESCRIPTIONS[family].into(),
            family: i32::try_from(family).ok()?,
            model_index,
            effort_index,
            efforts,
        })
    }
}

fn connect(ui: &EditorWindow, state: Editor) {
    let weak = ui.as_weak();
    let state = RefCell::new(state);
    let dispatch = Rc::new(move |edit| {
        if let Some(ui) = weak.upgrade()
            && let Err(error) = state.borrow_mut().handle(&ui, edit)
        {
            log_event("ERROR", "Editor", "operation failed");
            ui.set_error_message(error.into());
        }
    });
    let edit = dispatch.clone();
    ui.on_select_model(move |key, index| edit(Edit::Model(key, index)));
    let edit = dispatch.clone();
    ui.on_select_effort(move |key, index| edit(Edit::Effort(key, index)));
    let edit = dispatch.clone();
    ui.on_change_count(move |count| edit(Edit::Count(count)));
    let edit = dispatch.clone();
    ui.on_change_parallel(move |cap| edit(Edit::Parallel(cap)));
    let edit = dispatch.clone();
    ui.on_change_sizing(move |auto| edit(Edit::Sizing(auto)));
    let edit = dispatch.clone();
    ui.on_change_activation(move |automatic| edit(Edit::Activation(automatic)));
    let edit = dispatch.clone();
    ui.on_reset(move || edit(Edit::Reset));
    let edit = dispatch.clone();
    ui.on_apply(move || edit(Edit::Apply));
    let edit = dispatch.clone();
    ui.on_copy_prompt(move || edit(Edit::CopyPrompt));
    ui.on_uninstall(move || dispatch(Edit::Uninstall));

    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade()
            && ui.get_dirty()
        {
            ui.set_confirm_discard(true);
            return CloseRequestResponse::KeepWindowShown;
        }
        CloseRequestResponse::HideWindow
    });
    let weak = ui.as_weak();
    ui.on_discard(move || {
        if let Some(ui) = weak.upgrade()
            && let Err(error) = ui.hide()
        {
            ui.set_error_message(error.to_string().into());
        }
    });
}

fn strings(values: impl IntoIterator<Item = impl Into<SharedString>>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        values.into_iter().map(Into::into).collect::<Vec<_>>(),
    ))
}

fn effort_label(level: &str) -> String {
    if level == "xhigh" {
        return "Extra high".to_owned();
    }
    let mut chars = level.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Choice;
    use slint::{
        LogicalPosition, PhysicalSize, PlatformError,
        platform::{
            Platform, PointerEventButton, WindowAdapter, WindowEvent,
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        },
    };

    struct Headless;

    impl Platform for Headless {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }
    }

    fn click(ui: &EditorWindow, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        ui.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        ui.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        slint::platform::update_timers_and_animations();
    }

    fn profile() -> Profile {
        Profile {
            roles: vec![
                Choice {
                    model: "base".into(),
                    effort: "high".into()
                };
                4
            ],
            automatic: false,
            auto_size: false,
            max_concurrent: 1,
        }
    }

    #[test]
    fn pool_reuses_hidden_rows_and_does_not_save_them() {
        let mut draft = Draft::new(&profile());
        draft.resize(16);
        draft.profile.roles[18].model = "edited".into();
        draft.profile.max_concurrent = 16;
        draft.resize(1);
        assert_eq!(draft.selected().roles.len(), 4);
        assert_eq!(draft.profile.max_concurrent, 1);
        draft.resize(16);
        assert_eq!(draft.selected().roles[18].model, "edited");
        assert_eq!(draft.profile.roles[17].model, "base");
    }

    #[test]
    fn reset_restores_existing_hidden_rows_to_defaults() {
        let defaults = profile();
        let mut draft = Draft::new(&defaults);
        draft.resize(2);
        draft.profile.roles[4].model = "old".into();
        draft.reset(&defaults);
        assert_eq!(draft.selected(), defaults);

        draft.profile.roles[1].model = "new".into();
        draft.resize(3);
        assert_eq!(draft.profile.roles[4].model, "base");
        assert_eq!(draft.profile.roles[5].model, "new");
    }

    #[test]
    fn model_changes_keep_supported_effort_and_clear_unavailable_effort() {
        let mut draft = Draft::new(&profile());
        let catalog = Catalog {
            models: vec![
                crate::model::Model {
                    id: "compatible".into(),
                    levels: vec!["high".into()],
                },
                crate::model::Model {
                    id: "other".into(),
                    levels: vec!["medium".into()],
                },
            ],
            from_cache: true,
        };
        let key = workflow::key(1);
        draft.select_model(&catalog, &key, 0);
        assert_eq!(draft.profile.roles[1].effort, "high");
        draft.select_model(&catalog, &key, 1);
        assert!(draft.profile.roles[1].effort.is_empty());
        draft.select_effort(&catalog, &key, 0);
        assert_eq!(draft.profile.roles[1].effort, "medium");
    }

    #[test]
    fn headless_editor_saves_reopens_and_rejects_stale_changes()
    -> Result<(), Box<dyn std::error::Error>> {
        slint::platform::set_platform(Box::new(Headless))?;
        let home = tempfile::Builder::new()
            .prefix(".editor-test-")
            .tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let catalog = Catalog::fallback();
        let store = Store::new(home.path())?;
        let ui = create_window(Store::new(home.path())?, catalog.clone())?;
        ui.window().set_size(PhysicalSize::new(904, 761));
        ui.show()?;
        assert!(!ui.get_installed());
        assert!(ui.get_can_apply());

        click(&ui, 265.0, 207.0); // Auto sizing.
        assert!(ui.get_auto_size());
        ui.invoke_change_count(3);
        ui.invoke_change_parallel(2);
        assert_eq!(ui.get_parallel_counts().row_count(), 3);
        assert_eq!(ui.get_executors().row_count(), 3);
        click(&ui, 208.0, 111.0); // Other roles & activation.
        click(&ui, 795.0, 184.0); // Automatic activation.
        assert!(ui.get_automatic());

        let second = workflow::key(4);
        ui.invoke_select_effort(second.clone().into(), 5);
        let luna = catalog
            .models
            .iter()
            .position(|model| model.id == "gpt-6-luna")
            .ok_or("Luna is missing from the fallback catalog")?;
        ui.invoke_select_model(second.clone().into(), i32::try_from(luna)?);
        let row = ui
            .get_executors()
            .row_data(1)
            .ok_or("Second executor is missing")?;
        assert_eq!(row.model_index, i32::try_from(luna)?);
        assert_eq!(row.effort_index, -1);
        assert_eq!(row.efforts.row_count(), 5);
        assert!(!ui.get_can_apply());
        assert_eq!(
            ui.get_notice().as_str(),
            "Choose a model and effort for Executor 2."
        );
        ui.invoke_select_effort(second.into(), 3);
        assert!(ui.get_can_apply());
        click(&ui, 801.0, 725.0); // Install agents.
        assert!(ui.get_installed());
        assert!(!ui.get_dirty());

        let saved = store
            .read()?
            .ok_or("The editor did not create the receipt")?;
        assert!(saved.settings.auto_size && saved.settings.automatic);
        assert_eq!(
            (saved.settings.count(), saved.settings.max_concurrent),
            (3, 2)
        );
        assert_eq!(saved.settings.roles[4].model, "gpt-6-luna");
        assert_eq!(saved.settings.roles[4].effort, "xhigh");

        let reopened = create_window(Store::new(home.path())?, catalog.clone())?;
        assert!(reopened.get_auto_size() && reopened.get_automatic());
        assert_eq!(
            (reopened.get_executor_count(), reopened.get_max_parallel()),
            (3, 2)
        );
        assert_eq!(
            reopened
                .get_executors()
                .row_data(1)
                .ok_or("Reopened executor is missing")?
                .effort_index,
            3
        );
        assert!(!reopened.get_can_apply());
        reopened.invoke_reset();
        assert!(reopened.get_dirty());
        assert_eq!(reopened.get_executors().row_count(), 1);
        assert_eq!(
            reopened.get_notice().as_str(),
            "Saving retires 2 executor profile(s)."
        );
        reopened.invoke_apply();
        let current = store.read()?.ok_or("The reset profile was not saved")?;
        assert_eq!(current.settings, Profile::defaults(&catalog));

        ui.invoke_change_parallel(1);
        click(&ui, 801.0, 725.0); // Apply from the stale editor.
        assert!(
            ui.get_error_message()
                .contains("Settings changed in another window")
        );
        assert!(ui.get_dirty());
        assert_eq!(ui.get_max_parallel(), 1);
        assert_eq!(
            store
                .read()?
                .ok_or("The conflict removed the receipt")?
                .revision,
            current.revision
        );
        ui.set_error_message(SharedString::default());
        ui.window().dispatch_event(WindowEvent::CloseRequested);
        assert!(ui.get_confirm_discard());
        ui.invoke_discard();

        reopened.invoke_uninstall();
        assert!(reopened.get_error_message().is_empty());
        assert!(!reopened.get_installed());
        assert!(store.read()?.is_none());
        home.close()?;
        Ok(())
    }
}
