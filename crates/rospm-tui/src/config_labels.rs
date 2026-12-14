use std::collections::HashMap;

use crate::Text;

const LABELS: &[(&str, &str)] = &[
    ("basic", "Basic information"),
    ("environment", "Environment"),
    ("native", "Native environment"),
    ("pixi", "Pixi environment"),
    ("docker", "Docker environment"),
    ("build", "Build"),
    ("conda", "Conda environment"),
    ("managed", "Managed Conda environment"),
    ("workspaces", "Workspaces"),
    ("workspace", "Workspace"),
    ("dependencies", "Optional components"),
    ("rosdep", "rosdep"),
    ("targets", "Platform overrides"),
    ("target", "Platform"),
    ("target_add", "Additional packages"),
    ("target_replace", "Package replacements"),
    ("target_exclude", "Excluded packages"),
    ("env", "Environment variables"),
    ("env_new", "New"),
    ("env_delete", "Ctrl+D Delete variable"),
    (
        "env_delete_confirm",
        "Delete environment variable {name} and save the manifest?",
    ),
    ("env_exists", "Environment variable {name} already exists."),
    ("editor", "Editor integration"),
    ("editor_generate", "Generate IDE configuration"),
    (
        "editor_help",
        "Enable VS Code or CLion to generate source indexing configuration.",
    ),
    ("export", "Export"),
    ("schema_version", "Manifest version"),
    ("name", "Name"),
    ("save_name", "Enter Save"),
    ("description", "Description"),
    ("ros_distro", "ROS distribution"),
    ("platforms", "Target platforms"),
    ("provider", "Environment provider"),
    ("ubuntu", "Ubuntu version"),
    ("ros_base", "ROS base package"),
    ("pixi_manifest", "Pixi manifest"),
    ("docker_base_image", "Base image"),
    ("dockerfile", "Dockerfile"),
    ("docker_platforms", "Image platforms"),
    ("verify", "Verification commands"),
    ("conda_name", "Environment name"),
    ("conda_prefix", "Environment path"),
    ("conda_python", "Python version"),
    ("conda_channels", "Conda channels"),
    ("conda_environment_file", "Environment definition"),
    ("conda_lock_file", "Conda lockfile path"),
    ("workspace_path", "Workspace path"),
    ("workspace_sources", "Source manifest"),
    ("workspace_underlays", "Underlays"),
    ("colcon_defaults", "colcon defaults file"),
    ("colcon_mixins", "colcon mixins"),
    ("colcon_args", "Build arguments"),
    ("apt", "apt packages"),
    ("pip", "pip packages"),
    ("rosdep_enabled", "Enable rosdep"),
    ("rosdep_skip", "Skipped keys"),
    ("rosdep_sources", "Additional rosdep sources"),
    ("vscode", "VS Code"),
    ("clion", "CLion"),
    ("devcontainer", "Dev Containers"),
    ("compression", "Compression"),
    ("sign", "Sign export"),
    ("on", "Enabled"),
    ("off", "Disabled"),
    ("none", "None"),
    ("current", "Current"),
    ("ros_base_minimal", "Minimal (ROS Base)"),
    ("ros_base_desktop", "Desktop"),
    ("ros_base_default", "Distribution default"),
    (
        "apply",
        "Set {field} to {value}, save the manifest, and start Prepare environment?",
    ),
    (
        "saved_apply_failed",
        "The manifest was saved. Prepare environment could not start.",
    ),
    (
        "changed",
        "The manifest changed on disk. Refresh and try again.",
    ),
    (
        "busy",
        "A project task is in progress. Try again after it finishes.",
    ),
];

#[derive(Default)]
pub struct ConfigLabels(HashMap<&'static str, String>);

impl ConfigLabels {
    pub(crate) fn translated(mut translate: impl FnMut(&str) -> String) -> Self {
        Self(
            LABELS
                .iter()
                .map(|(key, _)| (*key, translate(key)))
                .collect(),
        )
    }

    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.0.get(key).map(String::as_str).unwrap_or_else(|| {
            LABELS
                .iter()
                .find_map(|(name, english)| (*name == key).then_some(*english))
                .unwrap_or(key)
        })
    }
}

pub(crate) fn section(text: &Text, path: &[&str]) -> String {
    let label = |key| text.config.get(key);
    match path {
        ["project"] => label("basic").into(),
        ["environment"] => label("environment").into(),
        ["environment", provider @ ("native" | "pixi" | "docker")] => label(provider).into(),
        ["build"] => label("build").into(),
        ["build", "conda"] => label("conda").into(),
        ["build", "conda", "managed"] => label("managed").into(),
        ["workspaces"] => label("workspaces").into(),
        ["workspaces", name] => format!("{} {}", label("workspace"), escaped(name)),
        ["dependencies"] => label("dependencies").into(),
        ["dependencies", "rosdep"] => label("rosdep").into(),
        ["target"] => label("targets").into(),
        ["target", platform] => format!("{} {}", label("target"), escaped(platform)),
        ["target", platform, group @ ("dependencies" | "replace" | "exclude")] => {
            let group = match *group {
                "dependencies" => "target_add",
                "replace" => "target_replace",
                _ => "target_exclude",
            };
            format!(
                "{} {} · {}",
                label("target"),
                escaped(platform),
                label(group)
            )
        }
        [key @ ("env" | "editor" | "export")] => label(key).into(),
        _ => escaped(&path.join(".")),
    }
}

pub(crate) fn field(text: &Text, path: &[&str]) -> String {
    let key = match path {
        ["schema_version"] => "schema_version",
        ["project", key @ ("name" | "description" | "ros_distro" | "platforms")] => key,
        ["environment", "provider"] => "provider",
        ["environment", "native", key @ ("ubuntu" | "ros_base")] => key,
        ["environment", "pixi", "manifest"] => "pixi_manifest",
        ["environment", "docker", "base_image"] => "docker_base_image",
        ["environment", "docker", "dockerfile"] => "dockerfile",
        ["environment", "docker", "platforms"] => "docker_platforms",
        ["build", "verify"] => "verify",
        ["build", "conda", "name"] => "conda_name",
        ["build", "conda", "prefix"] => "conda_prefix",
        ["build", "conda", "managed", "python"] => "conda_python",
        ["build", "conda", "managed", "channels"] => "conda_channels",
        ["build", "conda", "managed", "environment_file"] => "conda_environment_file",
        ["build", "conda", "managed", "lock_file"] => "conda_lock_file",
        ["workspaces", _, "path"] => "workspace_path",
        ["workspaces", _, "sources"] => "workspace_sources",
        ["workspaces", _, "underlays"] => "workspace_underlays",
        ["workspaces", _, "colcon", "defaults"] => "colcon_defaults",
        ["workspaces", _, "colcon", "mixins"] => "colcon_mixins",
        ["workspaces", _, "colcon", "build_args"] => "colcon_args",
        ["dependencies", key @ ("apt" | "pip")] => key,
        ["dependencies", "rosdep", "enabled"] => "rosdep_enabled",
        ["dependencies", "rosdep", "skip_keys"] => "rosdep_skip",
        ["dependencies", "rosdep", "extra_sources"] => "rosdep_sources",
        ["target", _, "dependencies" | "exclude", "apt"] => "apt",
        ["editor", key @ ("vscode" | "clion" | "devcontainer")] => key,
        ["export", key @ ("compression" | "sign")] => key,
        ["project" | "environment" | "build" | "workspaces" | "dependencies" | "target" | "env"
        | "editor" | "export"] => {
            return section(text, path);
        }
        _ => return escaped(path.last().copied().unwrap_or_default()),
    };
    text.config.get(key).into()
}

fn escaped(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_control() {
            escaped.extend(character.escape_default());
        } else {
            escaped.push(character);
        }
    }
    escaped
}
