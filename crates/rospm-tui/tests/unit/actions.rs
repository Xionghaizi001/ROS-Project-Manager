use super::*;
use ratatui::{backend::CrosstermBackend, layout::Rect, TerminalOptions, Viewport};
use rospm_core::run::{RunRequest, RunSignal, RunStatus};

#[derive(Default)]
struct TaskBackend {
    operations: Vec<Operation>,
    root: PathBuf,
    fail: bool,
}

impl RunBackend for TaskBackend {
    fn task(&mut self, root: &Path, _: Option<&Path>, operation: Operation) -> Result<TaskOutcome> {
        self.root = root.to_path_buf();
        self.operations.push(operation);
        if self.fail {
            anyhow::bail!("submission failed");
        }
        Ok(TaskOutcome::Detached {
            id: "new-task".into(),
        })
    }

    fn start(&mut self, _: &Path, _: RunRequest, _: bool) -> Result<()> {
        unreachable!()
    }
    fn start_debug(&mut self, _: &Path, _: &Path, _: &str) -> Result<crate::DebugStart> {
        unreachable!()
    }
    fn debug_tool_statuses(
        &mut self,
        _: &Path,
    ) -> Result<[rospm_core::probe::Status; crate::DEBUG_TOOLS.len()]> {
        unreachable!()
    }
    fn install_debug(&mut self, _: &Path, _: &str) -> Result<TaskOutcome> {
        unreachable!()
    }
    fn foreground(&mut self) -> Vec<RunStatus> {
        unreachable!()
    }
    fn background(&mut self, _: &Path) -> Result<Vec<RunStatus>> {
        unreachable!()
    }
    fn history(&mut self) -> Vec<RunStatus> {
        unreachable!()
    }
    fn signal(&mut self, _: &Path, _: &RunStatus, _: RunSignal) -> Result<()> {
        unreachable!()
    }
    fn close_foreground(&mut self) {
        unreachable!()
    }
    fn shell(&mut self, _: &Path, _: &Path) -> Result<()> {
        unreachable!()
    }
}

fn assert_task_page(page: &Option<InstallPage>, focused: Option<usize>, scroll: usize) {
    let Some(InstallPage::Run(page)) = page else {
        panic!("task page missing")
    };
    assert_eq!(page.focused_process(focused).unwrap().id, "new-task");
    assert_eq!(
        page.root(),
        Some(std::env::current_dir().unwrap().as_path())
    );
    assert_eq!(page.rows(&Text::default())[0].cells[0], "task/new-task");
    assert_eq!(focused, Some(1));
    assert_eq!(scroll, 0);
}

#[test]
fn confirmed_worker_actions_open_the_task_without_leaving_the_screen() {
    let mut bytes = Vec::new();
    let mut terminal = Terminal::with_options(
        CrosstermBackend::new(&mut bytes),
        TerminalOptions {
            viewport: Viewport::Fixed(Rect::new(0, 0, 80, 24)),
        },
    )
    .unwrap();
    let screen = Cell::new(Screen::Active);
    let mut backend = TaskBackend::default();
    for (pending, operation) in [
        (PendingConfirmation::Action(Action::Apply), Operation::Apply),
        (
            PendingConfirmation::Action(Action::Uninstall),
            Operation::Uninstall,
        ),
        (PendingConfirmation::Action(Action::Check), Operation::Check),
        (
            PendingConfirmation::Action(Action::Verify),
            Operation::Verify,
        ),
        (
            PendingConfirmation::Action(Action::DepsCheck),
            Operation::DepsCheck,
        ),
        (
            PendingConfirmation::Action(Action::DepsInstall),
            Operation::DepsInstall,
        ),
        (
            PendingConfirmation::Build { rebuild: false },
            Operation::Build,
        ),
        (
            PendingConfirmation::Build { rebuild: true },
            Operation::Rebuild,
        ),
    ] {
        let mut confirmation = Some(pending);
        let mut page = None;
        let mut focused = Some(7);
        let mut scroll = 10;
        execute_pending_confirmation(
            &mut confirmation,
            &mut terminal,
            &screen,
            None,
            &Text::default(),
            &mut None,
            &mut None,
            &mut page,
            &mut focused,
            &mut scroll,
            2,
            &mut Instant::now(),
            &mut |_| panic!("synchronous build"),
            &mut |_| panic!("synchronous action"),
            Some(&mut backend),
        )
        .unwrap();
        assert!(confirmation.is_none());
        assert!(screen.get() == Screen::Active);
        assert_eq!(backend.operations.last(), Some(&operation));
        assert_task_page(&page, focused, scroll);
    }
    drop(terminal);
    assert!(bytes.is_empty());
}

#[test]
fn installer_submission_and_errors_stay_in_the_page() {
    let mut bytes = Vec::new();
    let mut terminal = Terminal::with_options(
        CrosstermBackend::new(&mut bytes),
        TerminalOptions {
            viewport: Viewport::Fixed(Rect::new(0, 0, 80, 24)),
        },
    )
    .unwrap();
    let screen = Cell::new(Screen::Active);
    let mut backend = TaskBackend::default();
    for (page, operation, fail) in [
        (
            InstallPage::Conda {
                tool: ToolInstallation::Unavailable,
                action: None,
                notice: None,
            },
            Operation::CondaInstall,
            false,
        ),
        (InstallPage::Ros, Operation::Apply, false),
        (InstallPage::Components, Operation::ComponentsInstall, false),
        (InstallPage::Ros, Operation::Apply, true),
    ] {
        backend.fail = fail;
        let mut page = Some(page);
        let mut focused = Some(7);
        let mut scroll = 10;
        install(
            &mut terminal,
            &screen,
            None,
            &mut None,
            &mut page,
            &mut focused,
            &mut scroll,
            &Text::default(),
            &mut || panic!("synchronous install"),
            &mut || panic!("synchronous install"),
            Some(&mut backend),
            &mut Instant::now(),
        )
        .unwrap();
        assert!(screen.get() == Screen::Active);
        assert_eq!(backend.operations.last(), Some(&operation));
        assert_eq!(backend.root, std::env::current_dir().unwrap());
        if fail {
            assert!(
                matches!(page, Some(InstallPage::Detail { body, .. }) if body == "submission failed")
            );
            assert_eq!(focused, None);
            assert_eq!(scroll, 0);
        } else {
            assert_task_page(&page, focused, scroll);
        }
    }
    drop(terminal);
    assert!(bytes.is_empty());
}

#[test]
fn install_actions_use_task_operations_except_project_creation() {
    assert_eq!(task_operation(Action::Apply), Some(Operation::Apply));
    assert_eq!(
        task_operation(Action::DepsCheck),
        Some(Operation::DepsCheck)
    );
    assert_eq!(task_operation(Action::CreateProject), None);
}
