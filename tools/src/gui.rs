use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationCondition, IUIAutomationElement,
    IUIAutomationInvokePattern, IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern,
    ToggleState_On, TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_ControlTypePropertyId,
    UIA_GroupControlTypeId, UIA_InvokePatternId, UIA_NamePropertyId, UIA_PROPERTY_ID,
    UIA_SelectionItemPatternId, UIA_TogglePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};
use windows::core::BOOL;

const UI_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const NAVIGATION: &str = "Other roles & activation";
const APPLY: &str = "Apply changes";
type GuiResult<T> = Result<T, Box<dyn Error>>;

pub fn activate(exe: &Path, home: &Path, automatic: bool) -> Result<(), Box<dyn Error>> {
    let executable_dir = exe
        .parent()
        .ok_or("The editor needs a working directory.")?;
    let fixture_root = home
        .parent()
        .ok_or("The GUI fixture needs a parent directory.")?;
    if !exe.is_absolute() || !home.is_absolute() || executable_dir.parent() != Some(fixture_root) {
        return Err(
            "GUI comparison requires an absolute executable and a sibling fixture home.".into(),
        );
    }

    let receipt = home.join("skills/orchestrator/installation.json");
    let before = fs::read(&receipt)?;
    let _apartment = ComApartment::initialize()?;
    let automation = Automation::new()?;
    let mut editor = Editor(
        Command::new(exe)
            .current_dir(executable_dir)
            .env("CODEX_HOME", home)
            .env(
                "DOTNET_BUNDLE_EXTRACT_BASE_DIR",
                fixture_root.join("bundle"),
            )
            .spawn()?,
    );
    let result = save_activation(&mut editor, &automation, &receipt, &before, automatic);
    drop(editor);
    if result.is_err() {
        print_latest_log(executable_dir);
    }
    result
}

fn save_activation(
    editor: &mut Editor,
    automation: &Automation,
    receipt: &Path,
    before: &[u8],
    automatic: bool,
) -> GuiResult<()> {
    let pid = editor.0.id();
    let navigation = automation.name(NAVIGATION)?;
    let (hwnd, window) = wait_for(
        UI_TIMEOUT,
        "The editor window or page control was unavailable.",
        || {
            editor.ensure_running()?;
            automation.find_window(pid, &navigation)
        },
    )?;

    let (mode, sizing_label, short_sizing_label) = if automatic {
        ("Automatic", "Automatic executor count", "Auto")
    } else {
        ("Manual", "Manual executor count", "Manual")
    };
    let sizing = automation.name(sizing_label)?;
    let short_sizing = automation.name(short_sizing_label)?;
    let sizing_choice = wait_for(
        UI_TIMEOUT,
        &format!("The editor did not expose the {mode} executor count choice."),
        || {
            editor.ensure_running()?;
            match find(&window, &sizing)? {
                Some(choice) => Ok(Some(choice)),
                None => Ok(find(&window, &short_sizing)?),
            }
        },
    )?;
    use_control(&sizing_choice, sizing_label, pid)?;

    let page = wait_for(
        UI_TIMEOUT,
        "The editor did not expose the activation page.",
        || {
            editor.ensure_running()?;
            Ok(find(&window, &navigation)?)
        },
    )?;
    use_control(&page, NAVIGATION, pid)?;

    let activation_id = automation.condition(UIA_AutomationIdPropertyId, &mode.into())?;
    let activation_name = automation.name(mode)?;
    let activation_group = automation.group("Skill activation")?;
    let choice = wait_for(
        UI_TIMEOUT,
        &format!("The editor did not expose {mode} skill activation."),
        || {
            editor.ensure_running()?;
            if let Some(choice) = find(&window, &activation_id)? {
                return Ok(Some(choice));
            }
            match find(&window, &activation_group)? {
                Some(group) => Ok(find(&group, &activation_name)?),
                None => Ok(None),
            }
        },
    )?;
    use_control(&choice, mode, pid)?;

    let apply = automation.name(APPLY)?;
    let apply = wait_for(
        UI_TIMEOUT,
        &format!("The editor did not enable {APPLY} for {mode} activation."),
        || {
            editor.ensure_running()?;
            match find(&window, &apply)? {
                // SAFETY: The COM apartment and the element are alive on this thread.
                Some(control) if unsafe { control.CurrentIsEnabled()? }.as_bool() => {
                    Ok(Some(control))
                }
                _ => Ok(None),
            }
        },
    )?;
    use_control(&apply, APPLY, pid)?;

    wait_for(
        UI_TIMEOUT,
        &format!("The editor did not publish the {mode} activation receipt."),
        || {
            editor.ensure_running()?;
            match fs::read(receipt) {
                Ok(current) => Ok((current != before).then_some(())),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.into()),
            }
        },
    )?;
    editor.close(hwnd)
}

struct Editor(Child);

impl Editor {
    fn ensure_running(&mut self) -> GuiResult<()> {
        match self.0.try_wait()? {
            Some(status) => Err(format!("The editor exited with {status}.").into()),
            None => Ok(()),
        }
    }

    fn close(&mut self, hwnd: HWND) -> GuiResult<()> {
        self.ensure_running()?;
        if window_pid(hwnd) != self.0.id() {
            return Err("The editor no longer owns its window.".into());
        }
        // SAFETY: This handle was just confirmed to belong to the child. WM_CLOSE has no pointer arguments.
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))? };
        let status = self.wait_for_exit()?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("The editor exited after saving with {status}.").into())
        }
    }

    fn wait_for_exit(&mut self) -> GuiResult<ExitStatus> {
        wait_for(
            CLOSE_TIMEOUT,
            "The editor did not close within five seconds.",
            || Ok(self.0.try_wait()?),
        )
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) && self.0.kill().is_ok() {
            let _ = self.wait_for_exit();
        }
    }
}

struct ComApartment;

impl ComApartment {
    fn initialize() -> windows::core::Result<Self> {
        // SAFETY: The reserved pointer is null and this guard balances successful initialization.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: The guard stays on the calling thread and outlives the automation interfaces.
        unsafe { CoUninitialize() };
    }
}

struct Automation(IUIAutomation2);

impl Automation {
    fn new() -> windows::core::Result<Self> {
        // SAFETY: The caller initialized COM, and the requested in-process class supports IUIAutomation2.
        let client: IUIAutomation2 =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)? };
        // SAFETY: The client is live in this apartment. Both arguments are milliseconds.
        unsafe {
            client.SetConnectionTimeout(2_000)?;
            client.SetTransactionTimeout(2_000)?;
        }
        Ok(Self(client))
    }

    fn condition(
        &self,
        property: UIA_PROPERTY_ID,
        value: &VARIANT,
    ) -> windows::core::Result<IUIAutomationCondition> {
        // SAFETY: COM is initialized and the variant is valid for the synchronous call.
        unsafe { self.0.CreatePropertyCondition(property, value) }
    }

    fn name(&self, name: &str) -> windows::core::Result<IUIAutomationCondition> {
        self.condition(UIA_NamePropertyId, &name.into())
    }

    fn group(&self, name: &str) -> windows::core::Result<IUIAutomationCondition> {
        let caption = self.name(name)?;
        let kind = self.condition(UIA_ControlTypePropertyId, &UIA_GroupControlTypeId.0.into())?;
        // SAFETY: The conditions and automation client are live on this thread.
        unsafe { self.0.CreateAndCondition(&caption, &kind) }
    }

    fn find_window(
        &self,
        pid: u32,
        navigation: &IUIAutomationCondition,
    ) -> GuiResult<Option<(HWND, IUIAutomationElement)>> {
        let mut windows = EditorWindows {
            pid,
            handles: Vec::new(),
        };
        // SAFETY: EnumWindows calls collect_window synchronously with this live, exclusively borrowed context.
        unsafe { EnumWindows(Some(collect_window), LPARAM((&raw mut windows) as isize))? };
        for hwnd in windows.handles {
            // SAFETY: The client is live and the handle was obtained from EnumWindows for the child PID.
            let element = unsafe { self.0.ElementFromHandle(hwnd) };
            if let Ok(element) = element {
                // SAFETY: The element is live and COM remains initialized.
                let owner = unsafe { element.CurrentProcessId() };
                if owner.is_ok_and(|owner| u32::try_from(owner) == Ok(pid))
                    && find(&element, navigation).is_ok_and(|page| page.is_some())
                {
                    return Ok(Some((hwnd, element)));
                }
            }
        }
        Ok(None)
    }
}

struct EditorWindows {
    pid: u32,
    handles: Vec<HWND>,
}

unsafe extern "system" fn collect_window(hwnd: HWND, context: LPARAM) -> BOOL {
    // SAFETY: The caller passes the live mutable context only to the synchronous EnumWindows callback.
    let windows = unsafe { &mut *(context.0 as *mut EditorWindows) };
    // SAFETY: EnumWindows supplied the handle, and IsWindowVisible reads only window state.
    if window_pid(hwnd) == windows.pid && unsafe { IsWindowVisible(hwnd) }.as_bool() {
        windows.handles.push(hwnd);
    }
    true.into()
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: Win32 writes at most one u32 into this live output argument.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

fn find(
    parent: &IUIAutomationElement,
    query: &IUIAutomationCondition,
) -> windows::core::Result<Option<IUIAutomationElement>> {
    // SAFETY: All interfaces are live within the initialized apartment, and index zero requires a nonempty array.
    unsafe {
        let elements = parent.FindAll(TreeScope_Descendants, query)?;
        if elements.Length()? == 0 {
            Ok(None)
        } else {
            Ok(Some(elements.GetElement(0)?))
        }
    }
}

fn use_control(element: &IUIAutomationElement, name: &str, pid: u32) -> GuiResult<()> {
    // SAFETY: The element and requested patterns are live in this apartment. Actions are limited to the child.
    unsafe {
        if u32::try_from(element.CurrentProcessId()?) != Ok(pid) {
            return Err(format!("The control '{name}' belongs to another process.").into());
        }
        let result = if let Ok(pattern) =
            element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
        {
            pattern.Invoke()
        } else if let Ok(pattern) =
            element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
        {
            if pattern.CurrentToggleState()? == ToggleState_On {
                Ok(())
            } else {
                pattern.Toggle()
            }
        } else if let Ok(pattern) = element
            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
        {
            pattern.Select()
        } else {
            return Err(format!("The control '{name}' has no UI Automation action.").into());
        };
        result.map_err(|error| {
            format!("Could not activate '{name}' through UI Automation. {error}").into()
        })
    }
}

fn wait_for<T>(
    timeout: Duration,
    message: &str,
    mut poll: impl FnMut() -> GuiResult<Option<T>>,
) -> GuiResult<T> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(value) = poll()? {
            return Ok(value);
        }
        match deadline.checked_duration_since(Instant::now()) {
            Some(remaining) => thread::sleep(remaining.min(POLL_INTERVAL)),
            None => return Err(message.to_owned().into()),
        }
    }
}

fn print_latest_log(executable_dir: &Path) {
    let Ok(entries) = fs::read_dir(executable_dir.join("logs")) else {
        return;
    };
    let latest = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "log")
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .max_by_key(|(modified, _)| *modified);
    if let Some((_, path)) = latest
        && let Ok(log) = fs::read_to_string(path)
    {
        let count = log.lines().count();
        for line in log.lines().skip(count.saturating_sub(6)) {
            eprintln!("{line}");
        }
    }
}
