//! Local IDE configuration generated from source trees and available colcon metadata.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::manifest::Manifest;
use crate::package_xml::{find_package_files, IGNORE_MARKERS};
use crate::plan::write_atomic;
use crate::provider::native::colcon_bases;
use crate::worker::{resolve_workspace, WorkspaceLock, WorkspaceLockError};
use crate::{msg, Error, Message, Result};

const COMPILE_COMMANDS: &str = ".rospm/editor/compile_commands.json";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Vscode,
    Clion,
}

#[derive(Default)]
pub struct Report {
    pub written: Vec<PathBuf>,
    pub preserved: Vec<PathBuf>,
    pub compile_commands: usize,
    pub source_commands: usize,
    pub database: Option<PathBuf>,
    pub warnings: Vec<Message>,
}

impl Report {
    pub fn messages(&self) -> impl Iterator<Item = Message> + '_ {
        self.written
            .iter()
            .map(|path| msg!("cli.editor.written", path = path.display()))
            .chain(
                self.preserved
                    .iter()
                    .map(|path| msg!("cli.editor.preserved", path = path.display())),
            )
            .chain(
                self.database
                    .as_ref()
                    .filter(|_| self.compile_commands > 0)
                    .map(|path| {
                        msg!(
                            "cli.editor.database",
                            path = path.display(),
                            count = self.compile_commands
                        )
                    }),
            )
    }
}

pub fn generate(manifest_path: &Path, target: Option<Target>) -> Result<Report> {
    let parent = manifest_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let root = parent
        .canonicalize()
        .map_err(|error| Error::io(parent, error))?;
    let busy = |path: &Path| Error::Host(msg!("cli.err.workspace_busy", path = path.display()));
    let _project = WorkspaceLock::try_acquire_mutation(&root)
        .map_err(lock_error)?
        .ok_or_else(|| busy(&root))?;
    let manifest = Manifest::load(manifest_path)?;
    let vscode = target.map_or(manifest.editor.vscode, |target| target == Target::Vscode);
    let clion = target.map_or(manifest.editor.clion, |target| target == Target::Clion);
    let devcontainer = target.is_none() && manifest.editor.devcontainer;
    if !vscode && !clion {
        if devcontainer {
            return Err(Error::Host(msg!("cli.editor.docker_pending")));
        }
        return Ok(Report {
            warnings: vec![msg!("cli.editor.no_editors")],
            ..Report::default()
        });
    }

    let workspaces = manifest
        .workspaces
        .values()
        .map(|workspace| resolve_workspace(&root.join(&workspace.path)))
        .collect::<std::result::Result<BTreeSet<_>, _>>()
        .map_err(lock_error)?;
    let _workspaces = workspaces
        .iter()
        .filter(|path| **path != root)
        .map(|path| {
            WorkspaceLock::try_acquire_shared(path)
                .map_err(lock_error)?
                .ok_or_else(|| busy(path))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut report = write_configs(&root, &manifest, vscode)?;
    if report.compile_commands == 0 {
        if report.source_commands > 0 {
            report.warnings.push(msg!(
                "cli.editor.source_commands",
                count = report.source_commands
            ));
        } else if clion {
            report.warnings.push(msg!("cli.editor.no_sources"));
        }
    }
    if devcontainer {
        report.warnings.push(msg!("cli.editor.docker_pending"));
    }
    Ok(report)
}

fn lock_error(error: WorkspaceLockError) -> Error {
    Error::Host(Message::text(error.to_string()))
}

fn write_configs(root: &Path, manifest: &Manifest, vscode: bool) -> Result<Report> {
    let mut commands = compile_commands(root, manifest)?;
    let compile_commands = commands.len();
    if commands.is_empty() {
        commands = source_commands(root, manifest);
    }
    let path = root.join(COMPILE_COMMANDS);
    let mut report = Report {
        compile_commands,
        source_commands: commands.len() - compile_commands,
        database: Some(path.clone()),
        ..Report::default()
    };
    let contents = json_file(&commands);
    if fs::read(&path).ok().as_deref() != Some(&contents) {
        create_parent(&path)?;
        write_atomic(&path, &contents).map_err(|e| Error::io(&path, e))?;
        report.written.push(path);
    }

    if vscode {
        for (name, value) in vscode_files(root, manifest) {
            let path = root.join(".vscode").join(name);
            if write_new(&path, &json_file(&value))? {
                report.written.push(path);
            } else {
                report.preserved.push(path);
            }
        }
    }
    Ok(report)
}

fn compile_commands(root: &Path, manifest: &Manifest) -> Result<Vec<Value>> {
    let mut commands = Vec::new();
    for name in manifest.build_order()? {
        let workspace = &manifest.workspaces[&name];
        for base in colcon_bases(root, workspace, "build-base", "build") {
            let path = base.join("compile_commands.json");
            let contents = match fs::read(&path) {
                Ok(contents) => contents,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(Error::io(&path, e)),
            };
            let mut entries: Vec<Value> = serde_json::from_slice(&contents)
                .map_err(|e| Error::io(&path, io::Error::new(io::ErrorKind::InvalidData, e)))?;
            for entry in &mut entries {
                let directory = entry["directory"].as_str().ok_or_else(|| {
                    Error::Host(msg!("cli.editor.invalid_directory", path = path.display()))
                })?;
                if Path::new(directory).is_relative() {
                    let directory = base.join(directory);
                    let directory = directory.to_str().ok_or_else(|| {
                        Error::Host(msg!("cli.editor.invalid_directory", path = path.display()))
                    })?;
                    entry["directory"] = json!(directory);
                }
            }
            commands.extend(entries);
            break;
        }
    }
    Ok(commands)
}

fn ros_include(manifest: &Manifest) -> PathBuf {
    PathBuf::from(format!("/opt/ros/{}/include", manifest.project.ros_distro))
}

fn source_commands(root: &Path, manifest: &Manifest) -> Vec<Value> {
    let ros = ros_include(manifest);
    let mut ros_dirs: BTreeSet<_> = subdirectories(&ros).collect();
    ros_dirs.insert(ros);
    let mut includes = BTreeSet::new();
    let mut sources = BTreeSet::new();
    for workspace in manifest.workspaces.values() {
        let workspace = root.join(&workspace.path);
        let src = workspace.join("src");
        collect_sources(&src, 0, &mut sources);
        let packages = find_package_files(&src);
        for package in packages.iter().filter_map(|path| path.parent()) {
            let include = package.join("include");
            if include.is_dir() {
                includes.insert(include);
            }
        }
        let include = workspace.join("include");
        if include.is_dir() {
            includes.insert(include);
        }
        if let Ok(entries) = fs::read_dir(&workspace) {
            sources.extend(entries.flatten().filter_map(|entry| {
                let path = entry.path();
                (path.is_file() && source_compiler(&path).is_some()).then_some(path)
            }));
        }
    }
    let flags: Vec<_> = includes
        .iter()
        .filter_map(|path| path.to_str())
        .flat_map(|path| ["-I", path])
        // Some ROS packages ship names such as features.h that must not take precedence over libc.
        .chain(
            ros_dirs
                .iter()
                .filter_map(|path| path.to_str())
                .flat_map(|path| ["-idirafter", path]),
        )
        .collect();
    sources
        .iter()
        .filter_map(|path| {
            let (compiler, standard) = source_compiler(path)?;
            let file = path.to_str()?;
            let directory = path.parent()?.to_str()?;
            let mut arguments = vec![compiler, standard];
            arguments.extend(&flags);
            arguments.extend(["-c", file]);
            Some(json!({"directory": directory, "file": file, "arguments": arguments}))
        })
        .collect()
}

fn subdirectories(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            entry.file_type().ok()?.is_dir().then_some(path)
        })
}

fn collect_sources(dir: &Path, depth: usize, sources: &mut BTreeSet<PathBuf>) {
    // shortcut: bound source scans to conventional layouts, use colcon metadata for custom layouts.
    if depth > 12
        || IGNORE_MARKERS
            .iter()
            .any(|marker| dir.join(marker).exists())
    {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            collect_sources(&path, depth + 1, sources);
        } else if path.is_file() && source_compiler(&path).is_some() {
            sources.insert(path);
        }
    }
}

fn source_compiler(path: &Path) -> Option<(&'static str, &'static str)> {
    match path.extension()?.to_str()? {
        "c" => Some(("/usr/bin/cc", "-std=c11")),
        "C" | "cc" | "cpp" | "cxx" | "c++" => Some(("/usr/bin/c++", "-std=c++17")),
        _ => None,
    }
}

fn vscode_files(root: &Path, manifest: &Manifest) -> [(&'static str, Value); 3] {
    // MIEngine quotes the whole pipe argument without escaping inner quotes.
    let debugger_script = r#"set -e; rospm_env=$(rospm env --shell bash); eval \"$rospm_env\" >&2; exec ${debuggerCommand}"#;
    let ros_include = ros_include(manifest);
    let mut include_path = vec![format!("{}/**", ros_include.display())];
    let mut browse_path = vec![ros_include.display().to_string()];
    for workspace in manifest.workspaces.values() {
        for path in [workspace.path.join("src"), workspace.path.join("include")] {
            let path = if path.is_absolute() {
                path.display().to_string()
            } else {
                format!("${{workspaceFolder}}/{}", path.display())
            };
            include_path.push(format!("{path}/**"));
            browse_path.push(path);
        }
        for path in colcon_bases(root, workspace, "install-base", "install") {
            include_path.push(format!("{}/**/include/**", path.display()));
        }
    }
    [
        (
            "settings.json",
            json!({
                "terminal.integrated.profiles.linux": {
                    "ROSPM": { "path": "/bin/bash", "args": ["-c", "exec rospm shell"] }
                }
            }),
        ),
        (
            "c_cpp_properties.json",
            json!({
                "version": 4,
                "configurations": [{
                    "name": "ROSPM",
                    "compilerPath": "/usr/bin/g++",
                    "cppStandard": "c++17",
                    "includePath": include_path,
                    "browse": { "path": browse_path },
                    "compileCommands": [format!("${{workspaceFolder}}/{COMPILE_COMMANDS}")]
                }]
            }),
        ),
        (
            "launch.json",
            json!({
                "version": "0.2.0",
                "configurations": [{
                    "name": "ROSPM: Debug C++ node",
                    "type": "cppdbg",
                    "request": "launch",
                    "program": "${input:rospmNode}",
                    "cwd": "${workspaceFolder}",
                    "MIMode": "gdb",
                    "externalConsole": false,
                    "pipeTransport": {
                        "pipeProgram": "/bin/bash",
                        "pipeCwd": "${workspaceFolder}",
                        "pipeArgs": ["-c", debugger_script],
                        "debuggerPath": "/usr/bin/gdb"
                    }
                }],
                "inputs": [{
                    "id": "rospmNode",
                    "type": "promptString",
                    "description": "Absolute path to the installed C++ node"
                }]
            }),
        ),
    ]
}

fn json_file(value: &impl serde::Serialize) -> Vec<u8> {
    let mut contents = serde_json::to_vec_pretty(value).expect("serializable editor JSON");
    contents.push(b'\n');
    contents
}

fn create_parent(path: &Path) -> Result<()> {
    let parent = path.parent().expect("editor file has a parent");
    fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))
}

fn write_new(path: &Path, contents: &[u8]) -> Result<bool> {
    create_parent(path)?;
    let mut file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(Error::io(path, e)),
    };
    if let Err(e) = file.write_all(contents) {
        let _ = fs::remove_file(path);
        return Err(Error::io(path, e));
    }
    Ok(true)
}
