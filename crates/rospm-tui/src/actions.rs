use std::{
    cell::Cell,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::Result;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use ratatui::Terminal;
use rospm_core::{
    conda::ToolInstallation,
    worker::{Operation, WorkspaceLock},
};

use crate::{
    dashboard,
    navigation::{first_selectable, lock_project},
    runs,
    terminal::{command_screen, Screen},
    InstallPage, RunBackend, TaskOutcome, Text,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Apply,
    Uninstall,
    Check,
    Verify,
    DepsCheck,
    DepsInstall,
    CreateProject,
}

pub(super) enum PendingConfirmation {
    Action(Action),
    RecoverProject {
        path: PathBuf,
        conda: Option<String>,
    },
    AddProjectConda {
        path: PathBuf,
        name: String,
    },
    Build {
        rebuild: bool,
    },
    SaveConfig(Box<crate::config::Change>),
    GenerateEditor,
    InstallDebugTool {
        package: String,
    },
}

impl PendingConfirmation {
    pub(super) fn requires_confirmation(&self) -> bool {
        match self {
            Self::SaveConfig(change) => change.requires_apply() || change.deletes(),
            Self::GenerateEditor => false,
            _ => true,
        }
    }

    pub(super) fn prompt(&self, text: &Text) -> String {
        match self {
            Self::Action(action) => {
                format!("{} {}", text.confirm_action, action_label(*action, text))
            }
            Self::RecoverProject { .. } => text.confirm_recover_project.clone(),
            Self::AddProjectConda { name, .. } => {
                text.confirm_project_conda.replace("{name}", name)
            }
            Self::SaveConfig(change) if change.deletes() => text
                .config
                .get("env_delete_confirm")
                .replace("{name}", &change.label),
            Self::SaveConfig(change) => text
                .config
                .get("apply")
                .replace("{field}", &change.title)
                .replace("{value}", &change.label),
            Self::GenerateEditor => text.config.get("editor_generate").to_owned(),
            Self::Build { rebuild: true } => text.confirm_rebuild.clone(),
            Self::Build { rebuild: false } => text.confirm_build.clone(),
            Self::InstallDebugTool { package } => {
                format!("{} {package}", text.debug_confirm_install)
            }
        }
    }
}

fn action_label(action: Action, text: &Text) -> &str {
    match action {
        Action::Apply => &text.footer_apply,
        Action::Uninstall => &text.footer_uninstall,
        Action::Check => &text.footer_check,
        Action::Verify => &text.footer_verify,
        Action::DepsCheck => &text.footer_deps_check,
        Action::DepsInstall => &text.footer_deps_install,
        Action::CreateProject => &text.footer_create_project,
    }
}

fn task_operation(action: Action) -> Option<Operation> {
    Some(match action {
        Action::Apply => Operation::Apply,
        Action::Uninstall => Operation::Uninstall,
        Action::Check => Operation::Check,
        Action::Verify => Operation::Verify,
        Action::DepsCheck => Operation::DepsCheck,
        Action::DepsInstall => Operation::DepsInstall,
        Action::CreateProject => return None,
    })
}

pub(super) fn task_backend<'a>(
    runs: &'a mut Option<(&mut dyn RunBackend, u8)>,
) -> Option<&'a mut dyn RunBackend> {
    match runs {
        Some((backend, _)) if backend.has_task_worker() => Some(&mut **backend),
        None => None,
        Some(_) => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn install<B: ratatui::backend::Backend + Write>(
    terminal: &mut Terminal<B>,
    screen: &Cell<Screen>,
    manifest: Option<&Path>,
    dashboard: &mut Option<dashboard::Dashboard>,
    install_page: &mut Option<InstallPage>,
    focused_row: &mut Option<usize>,
    scroll: &mut usize,
    text: &Text,
    install_ros: &mut impl FnMut() -> Result<()>,
    install_components: &mut impl FnMut() -> Result<()>,
    backend: Option<&mut dyn RunBackend>,
    last_runtime_refresh: &mut Instant,
) -> Result<()> {
    if let Some(backend) = backend {
        let root = std::path::absolute(
            dashboard
                .as_ref()
                .map(|project| project.root.as_path())
                .unwrap_or_else(|| Path::new(".")),
        )?;
        let result = match install_page.as_ref() {
            Some(InstallPage::Ros) => backend.task(&root, manifest, Operation::Apply),
            Some(InstallPage::Conda { .. }) => {
                backend.task(&root, manifest, Operation::CondaInstall)
            }
            Some(InstallPage::Components) => {
                backend.task(&root, manifest, Operation::ComponentsInstall)
            }
            Some(InstallPage::DebugToolMissing { tool, .. }) => match dashboard.as_ref() {
                Some(project) => backend.install_debug(&project.manifest, tool),
                None => Err(anyhow::anyhow!("{}", text.debug_no_project)),
            },
            _ => unreachable!(),
        };
        if show_task_result(result, root, install_page, focused_row, scroll, text) {
            if let Some(project) = dashboard {
                project.installing = true;
            }
        }
        return Ok(());
    }
    command_screen(terminal, screen)?;
    disable_raw_mode()?;
    let result = match install_page.as_ref() {
        Some(InstallPage::Ros) => install_ros(),
        Some(InstallPage::Conda {
            tool: ToolInstallation::Needed(bootstrap),
            ..
        }) => bootstrap.perform(&mut io::stdout()).map_err(Into::into),
        Some(InstallPage::Components) => install_components(),
        Some(InstallPage::DebugToolMissing { .. }) => {
            Err(anyhow::anyhow!("{}", text.debug_no_project))
        }
        _ => unreachable!(),
    };
    if let Err(error) = result {
        eprintln!("{error:#}");
    }
    println!("Enter ↩");
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    enable_raw_mode()?;
    if let Some(page) = install_page {
        page.refresh();
    }
    *dashboard = dashboard::Dashboard::load(manifest, text)?;
    *scroll = 0;
    *last_runtime_refresh = Instant::now();
    Ok(())
}

fn show_task_result(
    result: Result<TaskOutcome>,
    root: PathBuf,
    install_page: &mut Option<InstallPage>,
    focused_row: &mut Option<usize>,
    scroll: &mut usize,
    text: &Text,
) -> bool {
    let started = match result {
        Ok(TaskOutcome::Detached { id }) => {
            let page = runs::Page::task(root, id);
            *focused_row = page.rows(text).iter().position(|row| row.selectable);
            *install_page = Some(InstallPage::Run(page));
            true
        }
        Ok(TaskOutcome::Completed) => false,
        Err(error) => {
            *install_page = Some(InstallPage::Detail {
                title: text.run_processes.clone(),
                body: format!("{error:#}"),
                return_to_ros: false,
            });
            *focused_row = None;
            false
        }
    };
    *scroll = 0;
    started
}

pub(super) fn request_action(confirmation: &mut Option<PendingConfirmation>, operation: Action) {
    *confirmation = Some(PendingConfirmation::Action(operation));
}

pub(super) fn request_compile(confirmation: &mut Option<PendingConfirmation>, rebuild: bool) {
    *confirmation = Some(PendingConfirmation::Build { rebuild });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_pending_confirmation<B: ratatui::backend::Backend + Write>(
    confirmation: &mut Option<PendingConfirmation>,
    terminal: &mut Terminal<B>,
    screen: &Cell<Screen>,
    manifest: Option<&Path>,
    text: &Text,
    dashboard: &mut Option<dashboard::Dashboard>,
    project_lock: &mut Option<WorkspaceLock>,
    install_page: &mut Option<InstallPage>,
    focused_row: &mut Option<usize>,
    scroll: &mut usize,
    selected: usize,
    last_runtime_refresh: &mut Instant,
    build: &mut impl FnMut(bool) -> Result<()>,
    action: &mut impl FnMut(Action) -> Result<()>,
    backend: Option<&mut dyn RunBackend>,
) -> Result<()> {
    let Some(pending) = confirmation.take() else {
        return Ok(());
    };
    let (pending, saved_config) = match pending {
        PendingConfirmation::SaveConfig(change) => {
            let Some(project) = dashboard.as_ref() else {
                return Ok(());
            };
            let path = project.manifest.clone();
            let apply = change.requires_apply();
            let title = change.title.clone();
            let result = dashboard::edit_manifest(&path, text.config.get("busy"), |_, contents| {
                anyhow::ensure!(
                    contents == change.source.as_ref(),
                    "{}",
                    text.config.get("changed")
                );
                let updated = change.edit()?;
                Ok((updated != contents).then_some(updated))
            });
            match result {
                Ok((manifest, contents)) => {
                    *dashboard = Some(dashboard::Dashboard::from_manifest(
                        path, manifest, &contents, text,
                    ));
                    *install_page = None;
                }
                Err(error) => {
                    if let Some(InstallPage::EditText(editor)) = install_page {
                        editor.error = Some(format!("{error:#}"));
                    } else {
                        *install_page = Some(InstallPage::Detail {
                            title,
                            body: format!("{error:#}"),
                            return_to_ros: false,
                        });
                    }
                }
            }
            *scroll = 0;
            *focused_row =
                first_selectable(dashboard.as_ref(), text, selected, install_page.as_ref());
            *last_runtime_refresh = Instant::now();
            if !apply || install_page.is_some() {
                return Ok(());
            }
            (PendingConfirmation::Action(Action::Apply), true)
        }
        pending => (pending, false),
    };
    let operation = match &pending {
        PendingConfirmation::Action(action) => task_operation(*action),
        PendingConfirmation::Build { rebuild: true } => Some(Operation::Rebuild),
        PendingConfirmation::Build { rebuild: false } => Some(Operation::Build),
        _ => None,
    };
    if let (Some(backend), Some(operation)) = (backend, operation) {
        let root = std::path::absolute(dashboard.as_ref().map_or_else(
            || {
                manifest
                    .and_then(Path::parent)
                    .unwrap_or_else(|| Path::new("."))
            },
            |project| project.root.as_path(),
        ))?;
        let result = backend.task(&root, manifest, operation).map_err(|error| {
            if saved_config {
                error.context(text.config.get("saved_apply_failed").to_owned())
            } else {
                error
            }
        });
        if show_task_result(result, root, install_page, focused_row, scroll, text) {
            if let Some(project) = dashboard {
                project.installing = true;
            }
        }
        return Ok(());
    }
    match pending {
        PendingConfirmation::Action(operation) => {
            execute_action(
                terminal,
                screen,
                &mut |operation| {
                    action(operation).map_err(|error| {
                        if saved_config {
                            error.context(text.config.get("saved_apply_failed").to_owned())
                        } else {
                            error
                        }
                    })
                },
                operation,
            )?;
        }
        PendingConfirmation::SaveConfig(_) => unreachable!(),
        PendingConfirmation::GenerateEditor => {
            let Some(project) = dashboard.as_ref() else {
                return Ok(());
            };
            let body = match rospm_core::editor::generate(&project.manifest, None) {
                Ok(report) => report
                    .messages()
                    .chain(report.warnings.iter().cloned())
                    .map(|message| message.to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
                Err(error) => error.to_string(),
            };
            *install_page = Some(InstallPage::Detail {
                title: text.config.get("editor_generate").to_owned(),
                body,
                return_to_ros: false,
            });
            *scroll = 0;
            *focused_row = None;
            return Ok(());
        }
        PendingConfirmation::RecoverProject { path, conda } => {
            let root = path.parent().unwrap_or_else(|| Path::new("."));
            let recovered = lock_project(root, text).and_then(|lease| {
                dashboard::recover_manifest(&path, &text.project_recovery_busy)
                    .map(|manifest| (manifest, lease))
            });
            match recovered {
                Ok(((manifest, contents), lease)) => {
                    if let Some(name) =
                        conda.filter(|name| dashboard::conda_project_name(&manifest) == Some(name))
                    {
                        *confirmation = Some(PendingConfirmation::AddProjectConda {
                            path: path.clone(),
                            name,
                        });
                    }
                    *dashboard = Some(dashboard::Dashboard::from_manifest(
                        path, manifest, &contents, text,
                    ));
                    *project_lock = Some(lease);
                    *install_page = None;
                }
                Err(error) => {
                    *install_page = Some(InstallPage::Detail {
                        title: text.project_scan_title.clone(),
                        body: format!("{error:#}"),
                        return_to_ros: false,
                    });
                }
            }
            *scroll = 0;
            *focused_row =
                first_selectable(dashboard.as_ref(), text, selected, install_page.as_ref());
            *last_runtime_refresh = Instant::now();
            return Ok(());
        }
        PendingConfirmation::AddProjectConda { path, name } => {
            match dashboard::add_conda(&path, &name, &text.project_recovery_busy) {
                Ok((manifest, contents)) => {
                    *dashboard = Some(dashboard::Dashboard::from_manifest(
                        path, manifest, &contents, text,
                    ));
                }
                Err(error) => {
                    *install_page = Some(InstallPage::Detail {
                        title: text.conda.clone(),
                        body: format!("{error:#}"),
                        return_to_ros: false,
                    });
                }
            }
            *scroll = 0;
            *focused_row =
                first_selectable(dashboard.as_ref(), text, selected, install_page.as_ref());
            *last_runtime_refresh = Instant::now();
            return Ok(());
        }
        PendingConfirmation::Build { rebuild } => {
            execute_compile(terminal, screen, build, rebuild)?;
        }
        PendingConfirmation::InstallDebugTool { package } => {
            if let Some(InstallPage::DebugToolMissing {
                package: current,
                install,
                ..
            }) = install_page
            {
                *install = *current == package;
            }
            return Ok(());
        }
    }
    *dashboard = dashboard::Dashboard::load(manifest, text)?;
    *scroll = 0;
    *focused_row = first_selectable(dashboard.as_ref(), text, selected, None);
    *last_runtime_refresh = Instant::now();
    Ok(())
}

fn execute_action<B: ratatui::backend::Backend + Write>(
    terminal: &mut Terminal<B>,
    screen: &Cell<Screen>,
    action: &mut impl FnMut(Action) -> Result<()>,
    operation: Action,
) -> Result<()> {
    command_screen(terminal, screen)?;
    disable_raw_mode()?;
    let mut answer = String::new();
    if let Err(error) = action(operation) {
        eprintln!("{error:#}");
    }
    println!("Enter ↩");
    io::stdin().read_line(&mut answer)?;
    enable_raw_mode()?;
    Ok(())
}

fn execute_compile<B: ratatui::backend::Backend + Write>(
    terminal: &mut Terminal<B>,
    screen: &Cell<Screen>,
    build: &mut impl FnMut(bool) -> Result<()>,
    rebuild: bool,
) -> Result<()> {
    command_screen(terminal, screen)?;
    disable_raw_mode()?;
    let mut answer = String::new();
    if let Err(error) = build(rebuild) {
        eprintln!("{error:#}");
    }
    println!("Enter ↩");
    io::stdin().read_line(&mut answer)?;
    enable_raw_mode()?;
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/actions.rs"]
mod tests;
