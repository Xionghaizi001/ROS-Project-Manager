mod common;

use std::fs;
use std::path::Path;

use common::{fixture, json, rospm};
use serde_json::Value;

const MANIFEST: &str = include_str!("../../rospm-core/tests/fixtures/minimal.toml");
const DATABASE: &str = ".rospm/editor/compile_commands.json";

fn editor(dir: &Path, args: &[&str]) -> Value {
    let out = rospm()
        .current_dir(dir)
        .args(["--json", "editor"])
        .args(args)
        .output()
        .unwrap();
    let result = json(&out);
    assert_eq!(out.status.success(), result["ok"] == true, "{result}");
    result
}

#[test]
fn generates_and_refreshes_editor_files_without_overwriting_user_settings() {
    let dir = fixture("editor");
    let manifest = dir.join("rospm.toml");
    fs::write(&manifest, MANIFEST).unwrap();
    assert!(editor(&dir, &[])["database"].is_null());
    for kind in ["devcontainer", "buildcontainer"] {
        assert_eq!(editor(&dir, &[kind])["ok"], false);
    }
    assert_eq!(editor(&dir, &["clion"])["compile_commands"], 0);
    assert!(dir.join(DATABASE).is_file());
    assert!(!dir.join(".vscode").exists());

    let configured = MANIFEST.replace(
        "[workspaces.main.colcon]",
        "[workspaces.main.colcon]\ndefaults = 'colcon.yaml'",
    );
    fs::write(
        &manifest,
        format!(
            "{configured}\n[workspaces.overlay]\npath = 'overlay'\nunderlays = ['main']\n\n\
             [editor]\nvscode = true\nclion = true\ndevcontainer = true\n"
        ),
    )
    .unwrap();
    fs::write(
        dir.join("colcon.yaml"),
        "build:\n  build-base: custom dir\n",
    )
    .unwrap();
    for (base, commands) in [
        ("ws/build", "[]"),
        (
            "ws/custom dir",
            r#"[{"directory":"pkg","file":"main.cpp","arguments":["c++","main.cpp"]}]"#,
        ),
        (
            "overlay/build",
            r#"[{"directory":"/other","file":"overlay.cpp","command":"c++ overlay.cpp"}]"#,
        ),
    ] {
        fs::create_dir_all(dir.join(base)).unwrap();
        fs::write(dir.join(base).join("compile_commands.json"), commands).unwrap();
    }
    fs::create_dir(dir.join(".vscode")).unwrap();
    let settings = dir.join(".vscode/settings.json");
    let original = "{\n  // user setting\n  \"editor.tabSize\": 2,\n}\n";
    fs::write(&settings, original).unwrap();
    let generated = editor(&dir, &[]);
    assert_eq!(generated["compile_commands"], 2);
    assert_eq!(generated["warnings"].as_array().unwrap().len(), 1);
    let read_json = |path: &str| -> Value {
        serde_json::from_slice(&fs::read(dir.join(path)).unwrap()).unwrap()
    };
    let commands = read_json(DATABASE);
    assert_eq!(
        commands[0]["directory"],
        dir.join("ws/custom dir/pkg").to_str().unwrap()
    );
    assert_eq!(commands[0]["arguments"][0], "c++");
    assert_eq!(commands[1]["directory"], "/other");
    assert_eq!(
        read_json(".vscode/c_cpp_properties.json")["configurations"][0]["compileCommands"][0],
        format!("${{workspaceFolder}}/{DATABASE}")
    );
    assert_eq!(
        read_json(".vscode/launch.json")["configurations"][0]["type"],
        "cppdbg"
    );
    assert_eq!(editor(&dir, &[])["written"], serde_json::json!([]));
    assert_eq!(fs::read_to_string(settings).unwrap(), original);

    fs::write(dir.join("overlay/build/compile_commands.json"), "invalid").unwrap();
    assert_eq!(editor(&dir, &[])["ok"], false);
    assert_eq!(read_json(DATABASE), commands);
}

#[test]
fn generates_source_indexing_before_any_build() {
    let dir = fixture("editor-source-index");
    fs::write(
        dir.join("rospm.toml"),
        format!("{MANIFEST}\n[editor]\nvscode = true\nclion = true\n"),
    )
    .unwrap();
    let package = dir.join("ws/src/my_pkg");
    fs::create_dir(package.join("include")).unwrap();
    let source = package.join("source with spaces.cpp");
    fs::write(&source, "int main() {}\n").unwrap();
    fs::create_dir(package.join("disabled")).unwrap();
    fs::write(package.join("disabled/COLCON_IGNORE"), "").unwrap();
    fs::write(package.join("disabled/example.c"), "").unwrap();

    let generated = editor(&dir, &[]);
    assert_eq!(generated["compile_commands"], 0);
    assert_eq!(generated["source_commands"], 1);
    let database: Value = serde_json::from_slice(&fs::read(dir.join(DATABASE)).unwrap()).unwrap();
    assert_eq!(database[0]["file"], source.to_str().unwrap());
    let arguments = database[0]["arguments"].as_array().unwrap();
    assert!(arguments
        .windows(2)
        .any(|args| { args[0] == "-I" && args[1] == package.join("include").to_str().unwrap() }));
    assert_eq!(arguments.last().unwrap(), source.to_str().unwrap());
    let config: Value =
        serde_json::from_slice(&fs::read(dir.join(".vscode/c_cpp_properties.json")).unwrap())
            .unwrap();
    let include_path = config["configurations"][0]["includePath"]
        .as_array()
        .unwrap();
    assert!(include_path.contains(&"${workspaceFolder}/ws/src/**".into()));
    assert!(include_path.contains(&"/opt/ros/jazzy/include/**".into()));
    for name in ["build", "install", "log"] {
        assert!(!dir.join("ws").join(name).exists());
    }

    let build = dir.join("ws/build");
    fs::create_dir(&build).unwrap();
    let real_commands = serde_json::json!([{
        "directory": package,
        "file": source,
        "arguments": ["c++", "-DREAL_FLAG", "-c", source],
    }]);
    fs::write(
        build.join("compile_commands.json"),
        real_commands.to_string(),
    )
    .unwrap();
    let refreshed = editor(&dir, &[]);
    assert_eq!(refreshed["compile_commands"], 1);
    assert_eq!(refreshed["source_commands"], 0);
    let database: Value = serde_json::from_slice(&fs::read(dir.join(DATABASE)).unwrap()).unwrap();
    assert_eq!(database, real_commands);
}

#[test]
fn editor_build_export_keeps_configured_cmake_arguments() {
    let dir = fixture("editor-build");
    let manifest = MANIFEST.replace(
        "[workspaces.main.colcon]",
        "[workspaces.main.colcon]\ndefaults = 'colcon.yaml'",
    );
    fs::write(
        dir.join("rospm.toml"),
        format!("{manifest}\n[editor]\nclion = true\n"),
    )
    .unwrap();
    fs::write(
        dir.join("colcon.yaml"),
        "build:\n  cmake-args: ['-DFROM_DEFAULTS=1']\n",
    )
    .unwrap();
    let preview = |args: &[&str]| {
        let out = rospm()
            .current_dir(&dir)
            .args(["build", "--dry-run"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    assert!(
        preview(&[]).contains("--cmake-args -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DFROM_DEFAULTS=1")
    );
    let explicit = preview(&[
        "--",
        "--cmake-args",
        "-DFROM_CLI=1",
        "--packages-select",
        "my_pkg",
    ]);
    assert!(explicit.contains(
        "--cmake-args -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DFROM_CLI=1 --packages-select my_pkg"
    ));
    assert!(!explicit.contains("-DFROM_DEFAULTS=1"));
}
