use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use rospm_core::run::{RunExit, RunRequest, RunSignal, RunStatus, Target};
use rospm_core::worker::{Operation, TaskSnapshot, TaskState};

use crate::{dashboard::Dashboard, pages::Entry, Text};

pub trait RunBackend {
    fn start(&mut self, root: &Path, request: RunRequest, background: bool) -> Result<()>;
    fn start_debug(&mut self, root: &Path, manifest: &Path, tool: &str) -> Result<DebugStart>;
    fn debug_tool_statuses(
        &mut self,
        manifest: &Path,
    ) -> Result<[rospm_core::probe::Status; crate::DEBUG_TOOLS.len()]>;
    fn install_debug(&mut self, manifest: &Path, tool: &str) -> Result<TaskOutcome>;
    fn foreground(&mut self) -> Vec<RunStatus>;
    fn background(&mut self, root: &Path) -> Result<Vec<RunStatus>>;
    fn history(&mut self) -> Vec<RunStatus>;
    fn signal(&mut self, root: &Path, process: &RunStatus, signal: RunSignal) -> Result<()>;
    fn close_foreground(&mut self);
    fn shell(&mut self, root: &Path, manifest: &Path) -> Result<()>;

    fn has_task_worker(&self) -> bool {
        false
    }

    fn check_sudo(&mut self) -> Result<()> {
        Ok(())
    }

    fn pending_authorization(&self) -> Option<&str> {
        None
    }

    fn authorize_task(&mut self, _root: &Path, _id: &str) -> Result<()> {
        anyhow::bail!("task authorization unavailable")
    }

    fn attach_task(&mut self, _root: &Path, _id: &str) -> Result<()> {
        anyhow::bail!("task attachment unavailable")
    }

    fn task(
        &mut self,
        _root: &Path,
        _manifest: Option<&Path>,
        _operation: Operation,
    ) -> Result<TaskOutcome> {
        anyhow::bail!("task worker unavailable")
    }
}

pub enum DebugStart {
    Started(RunStatus),
    Missing { package: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskOutcome {
    Completed,
    Detached { id: String },
}

pub(crate) enum Page {
    Form {
        target: Target,
        args: String,
        venv: String,
        edit: Option<usize>,
        start: Option<bool>,
        error: Option<String>,
    },
    Processes {
        root: PathBuf,
        list: Vec<RunStatus>,
        selected: Option<RunStatus>,
        signal: Option<RunSignal>,
        attach: bool,
        error: Option<String>,
    },
}

impl Page {
    pub fn form(target: Target) -> Self {
        Self::Form {
            target,
            args: String::new(),
            venv: String::new(),
            edit: None,
            start: None,
            error: None,
        }
    }

    pub fn processes(root: PathBuf, list: Vec<RunStatus>, error: Option<String>) -> Self {
        Self::Processes {
            root,
            list,
            selected: None,
            signal: None,
            attach: false,
            error,
        }
    }

    pub fn task(root: PathBuf, id: String) -> Self {
        let process = RunStatus {
            target: format!("task/{id}"),
            task_snapshot: Some(TaskSnapshot {
                task_id: id.clone(),
                state: TaskState::Pending,
                step: 0,
                total_steps: None,
                log_cursor: 0,
                result: None,
            }),
            id,
            background: true,
            task: true,
            task_connected: true,
            shell: false,
            last_command: None,
            pid: None,
            suspended: false,
            output_fd: None,
            exit: None,
        };
        Self::Processes {
            root,
            list: vec![process.clone()],
            selected: Some(process),
            signal: None,
            attach: false,
            error: None,
        }
    }

    pub fn title(&self, text: &Text) -> String {
        match self {
            Self::Form { target, .. } => format!("{}/{}", target.package, target.name),
            Self::Processes { selected, .. } => selected.as_ref().map_or_else(
                || text.run_processes.clone(),
                |process| format!("{} / {}", text.run_processes, process.target),
            ),
        }
    }

    pub fn rows(&self, text: &Text) -> Vec<Entry> {
        let (mut rows, error) = match self {
            Self::Form {
                args,
                venv,
                edit,
                error,
                ..
            } => {
                let mut rows = vec![
                    Entry::link(&text.run_foreground),
                    Entry::link(&text.run_background),
                    Entry::link(&text.run_args),
                    Entry::link(&text.run_venv),
                ];
                rows[2].cells[2] = args.clone();
                rows[3].cells[2] = if venv.is_empty() && *edit != Some(3) {
                    text.run_venv_help.clone()
                } else {
                    venv.clone()
                };
                if let Some(index) = *edit {
                    rows[index].cells[2].push('▏');
                }
                (rows, error)
            }
            Self::Processes {
                list,
                selected,
                error,
                ..
            } => {
                let mut rows = Vec::new();
                if let Some(process) = selected {
                    rows.push(process_row(process, text));
                    rows[0].selectable = false;
                    if controllable(process) && process.task {
                        rows.extend([
                            Entry::link(&text.task_attach),
                            Entry::link(&text.task_cancel),
                        ]);
                    } else if controllable(process) {
                        if process.shell {
                            rows.push(Entry::link(&text.shell_attach));
                        }
                        rows.extend([
                            Entry::link(&text.run_terminate),
                            Entry::link(&text.run_kill),
                            Entry::link(if process.suspended {
                                &text.run_resume
                            } else {
                                &text.run_suspend
                            }),
                        ]);
                    }
                } else {
                    let (active, history) = list.split_at(active_count(list));
                    for (title, entries, empty) in [
                        (&text.run_current, active, &text.run_idle),
                        (&text.run_history, history, &text.run_no_history),
                    ] {
                        let mut heading = Entry::value(
                            title,
                            if entries.is_empty() {
                                empty.as_str()
                            } else {
                                ""
                            },
                        );
                        heading.heading = true;
                        rows.push(heading);
                        rows.extend(entries.iter().map(|process| process_row(process, text)));
                    }
                }
                (rows, error)
            }
        };
        if let Some(error) = error {
            rows.push(Entry::value(&text.status, error));
        }
        rows
    }

    pub fn activate(&mut self, index: usize) -> Option<usize> {
        match self {
            Self::Form { edit, start, .. } => match index {
                0 | 1 => *start = Some(index == 1),
                2 | 3 => *edit = Some(index),
                _ => {}
            },
            Self::Processes {
                list,
                selected,
                signal,
                attach,
                error,
                ..
            } => {
                if let Some(process) = selected.as_ref().filter(|process| controllable(process)) {
                    if process.task {
                        *attach = index == 1;
                        *signal = (index == 2).then_some(RunSignal::Terminate);
                    } else {
                        let index = if process.shell {
                            *attach = index == 1;
                            index.saturating_sub(1)
                        } else {
                            index
                        };
                        *signal = match index {
                            1 => Some(RunSignal::Terminate),
                            2 => Some(RunSignal::Kill),
                            3 if process.suspended => Some(RunSignal::Resume),
                            3 => Some(RunSignal::Suspend),
                            _ => None,
                        };
                    }
                } else if selected.is_none() {
                    let process = process_at(list, index)?;
                    *selected = Some(process.clone());
                    *error = None;
                    return controllable(process).then_some(1);
                }
            }
        }
        Some(index)
    }

    pub fn is_processes(&self) -> bool {
        matches!(self, Self::Processes { .. })
    }

    pub fn root(&self) -> Option<&Path> {
        match self {
            Self::Processes { root, .. } => Some(root),
            Self::Form { .. } => None,
        }
    }

    pub fn take_task_attach(&mut self) -> Option<String> {
        if let Self::Processes {
            selected: Some(process),
            attach,
            ..
        } = self
        {
            if std::mem::take(attach) && process.task && controllable(process) {
                return Some(process.id.clone());
            }
        }
        None
    }

    pub fn take_shell_attach(&mut self) -> bool {
        if let Self::Processes {
            selected: Some(process),
            attach,
            ..
        } = self
        {
            if process.shell {
                return std::mem::take(attach) && controllable(process);
            }
        }
        false
    }

    pub fn focused_process(&self, focused: Option<usize>) -> Option<&RunStatus> {
        match self {
            Self::Processes { list, selected, .. } => selected
                .as_ref()
                .or_else(|| focused.and_then(|index| process_at(list, index))),
            Self::Form { .. } => None,
        }
    }

    pub fn edit_key(&mut self, key: KeyEvent) -> bool {
        let Self::Form {
            args,
            venv,
            edit: Some(index),
            ..
        } = self
        else {
            return false;
        };
        let input = if *index == 2 { args } else { venv };
        match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                if let Self::Form { edit, .. } = self {
                    *edit = None;
                }
            }
            KeyCode::Backspace => {
                input.pop();
            }
            KeyCode::Char(ch)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                input.push(ch);
            }
            _ => {}
        }
        true
    }

    pub fn back(&mut self) -> bool {
        match self {
            Self::Processes { selected, .. } => selected.take().is_some(),
            Self::Form { edit, .. } => edit.take().is_some(),
        }
    }

    // Return true when a launch was accepted and the target list should reopen.
    pub fn dispatch(
        &mut self,
        backend: &mut dyn RunBackend,
        project: Option<&Dashboard>,
        verbosity: u8,
        text: &Text,
    ) -> bool {
        match self {
            Self::Form {
                target,
                args,
                venv,
                start,
                error,
                ..
            } => {
                let Some(project) = project else {
                    return false;
                };
                let Some(background) = start.take() else {
                    return false;
                };
                let result = (|| {
                    let args = shlex::split(args).with_context(|| text.run_bad_args.clone())?;
                    let venv = venv.trim();
                    let cwd = std::env::current_dir()?;
                    backend.start(
                        &project.root,
                        RunRequest {
                            manifest: cwd.join(&project.manifest),
                            kind: target.kind,
                            package: target.package.clone(),
                            name: target.name.clone(),
                            args,
                            venv: venv == "--venv",
                            venv_path: (!venv.is_empty() && venv != "--venv")
                                .then(|| cwd.join(venv)),
                            verbosity,
                        },
                        background,
                    )
                })();
                *error = result.as_ref().err().map(|error| format!("{error:#}"));
                result.is_ok()
            }
            Self::Processes {
                root,
                selected,
                signal,
                error,
                ..
            } => {
                if let (Some(process), Some(signal)) = (selected, signal.take()) {
                    *error = backend
                        .signal(root, process, signal)
                        .err()
                        .map(|error| format!("{error:#}"));
                }
                false
            }
        }
    }

    pub fn refresh(
        &mut self,
        list: &[RunStatus],
        query_error: Option<&str>,
        focus: &mut Option<usize>,
        text: &Text,
    ) {
        let Self::Processes {
            list: current,
            selected,
            error,
            ..
        } = self
        else {
            return;
        };
        if let Some(process) = selected {
            if let Some(updated) = list.iter().find(|item| item.id == process.id) {
                if controllable(process) != controllable(updated) {
                    *focus = controllable(updated).then_some(1);
                }
                *process = updated.clone();
            } else if query_error.is_none() || !process.background {
                *selected = None;
                *focus = first_process(list);
                *error = Some(text.run_gone.clone());
            }
        } else {
            let focused = focus.and_then(|index| process_at(current, index));
            *focus = focused
                .and_then(|process| list.iter().position(|item| item.id == process.id))
                .map(|index| index + if index < active_count(list) { 1 } else { 2 })
                .or_else(|| first_process(list));
        }
        current.clear();
        current.extend_from_slice(list);
        if let Some(query_error) = query_error {
            *error = Some(query_error.into());
        }
    }
}

fn active_count(list: &[RunStatus]) -> usize {
    list.iter().take_while(|item| item.exit.is_none()).count()
}

fn process_at(list: &[RunStatus], row: usize) -> Option<&RunStatus> {
    let boundary = active_count(list) + 1;
    if row == 0 || row == boundary {
        return None;
    }
    list.get(row - if row < boundary { 1 } else { 2 })
}

fn first_process(list: &[RunStatus]) -> Option<usize> {
    list.first()
        .map(|process| if process.exit.is_none() { 1 } else { 2 })
}

fn controllable(process: &RunStatus) -> bool {
    process.exit.is_none()
        && if process.task {
            process.task_connected && process.task_snapshot.is_some()
        } else {
            process.pid.is_some()
        }
}

fn process_row(process: &RunStatus, text: &Text) -> Entry {
    let mut row = Entry::link(&process.target);
    if let Some(snapshot) = &process.task_snapshot {
        row.cells[1] = match snapshot.state {
            TaskState::Pending => &text.task_pending,
            TaskState::Running => &text.running,
            TaskState::WaitingConfirmation => &text.task_waiting_confirmation,
            TaskState::WaitingAuthorization => &text.task_waiting_authorization,
            TaskState::CancelRequested => &text.task_cancelling,
            TaskState::Succeeded => &text.task_succeeded,
            TaskState::Failed => &text.task_failed,
            TaskState::Cancelled => &text.task_cancelled,
            TaskState::Interrupted => &text.task_interrupted,
            TaskState::Unknown => &text.status_unknown,
        }
        .clone();
        if !process.task_connected && !snapshot.state.is_terminal() {
            row.cells[1] = format!("{} · {}", text.task_offline, row.cells[1]);
        }
        row.cells[2] = snapshot
            .result
            .as_ref()
            .and_then(|result| result.error.clone())
            .unwrap_or_else(|| {
                format!(
                    "{} {} / {}",
                    text.task_step,
                    snapshot.step,
                    snapshot
                        .total_steps
                        .map_or_else(|| "?".into(), |total| total.to_string())
                )
            });
        return row;
    }
    row.cells[1] = if process.task && process.exit.is_none() {
        text.installing.clone()
    } else if process.exit.is_some() {
        text.run_exited.clone()
    } else if process.shell {
        text.shell_detached.clone()
    } else if process.background {
        text.run_background.clone()
    } else {
        text.run_foreground.clone()
    }
    .clone();
    row.cells[2] = match (process.exit, process.pid) {
        (Some(RunExit::Code(code)), _) => format!("{} {code}", text.run_exit_code),
        (Some(RunExit::Signal(signal)), _) => format!("{} {signal}", text.run_exit_signal),
        (Some(RunExit::Unknown), _) => text.run_exit_unknown.clone(),
        (None, Some(pid)) => format!(
            "PID {pid} · {}",
            if process.suspended {
                &text.run_suspended
            } else {
                &text.running
            }
        ),
        (None, None) => text.run_starting.clone(),
    };
    if let Some(command) = &process.last_command {
        let command: String = command
            .chars()
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .collect();
        row.cells[2].push_str(&format!(" · {}: {command}", text.shell_last_command));
    }
    row
}

#[cfg(test)]
#[path = "../tests/unit/runs.rs"]
mod tests;
