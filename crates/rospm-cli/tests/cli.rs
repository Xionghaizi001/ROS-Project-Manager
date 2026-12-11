//! End-to-end checks of the `rospm` binary for the P1 `init` / `check` paths.
//! They only touch a temporary directory and never modify the system.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::*;

#[test]
fn check_shows_replacement_sources_in_both_languages_without_writing_the_manifest() {
    let dir = fixture("replacement-notes");
    let text = r#"
schema_version = 1
[project]
name = "replacements"
ros_distro = "jazzy"
platforms = ["linux-x86_64", "linux-aarch64"]
[environment]
provider = "native"
[workspaces.main]
path = "ws"
[dependencies]
apt = ["gcc-x86-64-linux-gnu", "g++-x86-64-linux-gnu"]
[target.linux-aarch64.replace]
"g++-x86-64-linux-gnu" = "custom-cxx"
"#;
    fs::write(dir.join("rospm.toml"), text).unwrap();
    for (lang, builtin, user) in [
        ("en", "built-in mappings", "manifest override"),
        ("zh", "内置映射表", "用户清单覆盖"),
    ] {
        let out = rospm()
            .current_dir(&dir)
            .args(["--lang", lang, "check", "--json"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v = json(&out);
        assert_eq!(
            v["effective_apt"]["linux-aarch64"],
            serde_json::json!(["gcc-aarch64-linux-gnu", "custom-cxx"])
        );
        assert_eq!(
            v["effective_apt"]["linux-x86_64"],
            serde_json::json!(["gcc-x86-64-linux-gnu", "g++-x86-64-linux-gnu"])
        );
        let notes = v["notes"].to_string();
        assert!(notes.contains(builtin) && notes.contains(user), "{notes}");
        assert!(notes.contains("gcc-x86-64-linux-gnu -> gcc-aarch64-linux-gnu"));
        assert!(!notes.contains("replacement.builtin"));
    }
    assert_eq!(fs::read_to_string(dir.join("rospm.toml")).unwrap(), text);
    assert!(!dir.join(".rospm").exists());
}

#[test]
fn init_from_env_writes_a_valid_manifest_that_check_accepts() {
    let dir = fixture("init");
    let manifest = dir.join("rospm.toml");
    let config_home = enable_vcs_detection(&dir);

    let out = rospm()
        .current_dir(&dir)
        .env("XDG_CONFIG_HOME", &config_home)
        .args(["init", "--from-env", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json(&out);
    assert_eq!(v["ok"], true);
    let ws = v["draft"]["workspaces"].as_array().unwrap();
    assert_eq!(ws.len(), 1, "{v:#}");
    assert_eq!(ws[0]["name"], "main");
    assert_eq!(ws[0]["path"], "ws");
    assert_eq!(ws[0]["sources"], "main.repos");
    assert!(manifest.is_file());
    let text = fs::read_to_string(&manifest).unwrap();
    assert!(
        text.contains("TODO"),
        "a draft without any TODO is suspicious:\n{text}"
    );
    assert!(text.contains("#   rclcpp"), "{text}");
    let apt_line = text
        .lines()
        .find(|line| line.starts_with("apt = "))
        .unwrap();
    assert!(apt_line.starts_with("apt = []") && !apt_line.contains("TODO"));
    assert!(v["draft"]["todos"]
        .as_array()
        .unwrap()
        .iter()
        .all(|todo| !todo.as_str().unwrap().contains("dependencies.apt")));

    // Refuses to overwrite without --force, like the template path.
    let out = rospm()
        .current_dir(&dir)
        .args(["init", "--from-env"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--force"));

    // The drafted manifest passes `check`, and the host is probed.
    let out = rospm()
        .current_dir(&dir)
        .env("XDG_CONFIG_HOME", &config_home)
        .args(["check", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json(&out);
    assert_eq!(v["ok"], true);
    assert_eq!(v["build_order"], serde_json::json!(["main"]));
    let env = &v["environment"];
    assert_eq!(env["probed"], true);
    let items = env["items"].as_array().unwrap();
    let demos = items
        .iter()
        .find(|i| i["subject"] == "main: src/ros2/demos")
        .expect("repo from main.repos is reported");
    assert_eq!(demos["status"], "missing");
    assert_eq!(demos["actual"], "not imported");
    let pkgs = items.iter().find(|i| i["subject"] == "main: ws").unwrap();
    assert_eq!(pkgs["actual"], "1 package");
    assert_eq!(env["ready"], false);

    // --strict turns "not ready" into a non-zero exit; without it check is advisory.
    let out = rospm()
        .current_dir(&dir)
        .env("XDG_CONFIG_HOME", &config_home)
        .args(["check", "--strict"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("not ready"));
}

#[test]
fn vcs_detection_requires_an_explicit_boolean_opt_in() {
    let dir = fixture("vcs-detection");
    let config_home = dir.join(".config");
    let config_dir = config_home.join("rospm");
    fs::create_dir_all(&config_dir).unwrap();
    fs::write(
        dir.join("rospm.toml"),
        include_str!("../../rospm-core/tests/fixtures/minimal.toml"),
    )
    .unwrap();

    let run = |args: &[&str]| {
        let out = rospm()
            .current_dir(&dir)
            .env("XDG_CONFIG_HOME", &config_home)
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        json(&out)
    };
    for (contents, enabled) in [
        (None, false),
        (Some("vcs_detection = false"), false),
        (Some("vcs_detection = \"true\""), false),
        (Some("vcs_detection = true\n["), false),
        (Some("vcs_detection = true"), true),
    ] {
        if let Some(contents) = contents {
            fs::write(config_dir.join("config.toml"), contents).unwrap();
        }

        let init = run(&[
            "--manifest",
            "detected.toml",
            "init",
            "--from-env",
            "--force",
        ]);
        let workspace = &init["draft"]["workspaces"][0];
        assert_eq!(workspace["packages"], 1, "{init}");
        assert_eq!(
            workspace["sources"].as_str(),
            enabled.then_some("main.repos")
        );

        let check = run(&["check"]);
        let rows = check["environment"]["items"].as_array().unwrap();
        assert_eq!(rows.iter().any(|row| row["area"] == "source"), enabled);
        assert_eq!(rows.iter().any(|row| row["subject"] == "vcs"), enabled);

        let doctor = run(&["doctor", "--no-network"]);
        let tools = doctor["tools"].as_array().unwrap();
        assert_eq!(tools.iter().any(|tool| tool["tool"] == "vcs"), enabled);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn init_base_picks_the_metapackage() {
    let dir = fixture("base");
    let out = rospm()
        .current_dir(&dir)
        .args(["init", "--distro", "jazzy", "--base", "desktop"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = fs::read_to_string(dir.join("rospm.toml")).unwrap();
    assert!(
        text.contains("\nros_base = \"ros-jazzy-desktop\""),
        "{text}"
    );

    let out = rospm()
        .current_dir(&dir)
        .args(["init", "--force", "--distro", "jazzy", "--base", "ros-base"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = fs::read_to_string(dir.join("rospm.toml")).unwrap();
    assert!(
        text.contains("\nros_base = \"ros-jazzy-ros-base\""),
        "{text}"
    );

    let out = rospm()
        .current_dir(&dir)
        .args(["init", "--force", "--base", "desktop-full"])
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "unknown flavor must be rejected by clap"
    );
}

#[test]
fn apply_distro_conflicts_with_locked_and_dry_run_keeps_manifest() {
    let dir = fixture("apply-distro");
    let out = rospm()
        .current_dir(&dir)
        .args(["init", "--distro", "jazzy", "--base", "desktop"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let path = dir.join("rospm.toml");
    let original = fs::read_to_string(&path).unwrap();
    let out = rospm()
        .current_dir(&dir)
        .args(["apply", "--locked", "--distro", "humble", "--dry-run"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr)
        .contains("run `rospm apply --distro <name>` first, then `rospm lock`"));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);

    let os = rospm_core::probe::OsRelease::load();
    if let Some(os) = os.filter(|os| os.is_ubuntu()) {
        let distro = match os.version_id.as_deref() {
            Some("22.04") => "humble",
            Some("24.04") => "rolling",
            _ => return,
        };
        let out = rospm()
            .current_dir(&dir)
            .args(["apply", "--distro", distro, "--dry-run"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains(&format!("native, {distro},")), "{stdout}");
        assert!(
            stdout.contains(&format!("ros-{distro}-desktop")),
            "{stdout}"
        );
        assert!(
            stdout.contains(&format!("[1] write {}", path.display())),
            "{stdout}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}

#[test]
fn uninstall_refuses_without_a_terminal_and_dry_run_only_prints() {
    let dir = fixture("uninstall-noninteractive");
    let example = dir.join("rospm.toml");
    fs::write(
        &example,
        include_str!("../../rospm-core/tests/fixtures/minimal.toml"),
    )
    .unwrap();
    let manifest = example.to_string_lossy().into_owned();
    // Planning needs dpkg-query; on hosts without it the command must fail
    // cleanly rather than guess.
    let has_dpkg = which::which("dpkg-query").is_ok();

    let out = rospm()
        .args(["--manifest", &manifest, "uninstall", "--dry-run"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if has_dpkg {
        assert!(out.status.success(), "{stderr}");
        assert!(stdout.contains("# plan: uninstall ROS jazzy"), "{stdout}");
        assert!(stdout.contains("dry-run: nothing executed"), "{stdout}");
    } else {
        assert!(!out.status.success());
        assert!(stderr.contains("dpkg-query"), "{stderr}");
    }

    // No --yes and stdin is a pipe: nothing may be executed.
    let out = rospm()
        .args(["--manifest", &manifest, "uninstall"])
        .stdin(std::process::Stdio::piped())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    if stdout.contains("nothing to do") {
        // Host without ROS: an empty plan needs no confirmation.
        assert!(out.status.success(), "{stderr}");
    } else {
        assert!(!out.status.success());
        assert!(
            stderr.contains("--yes") || stderr.contains("dpkg-query"),
            "stdout: {stdout}\nstderr: {stderr}"
        );
    }
    assert!(!stdout.contains("==> ["), "a step was executed:\n{stdout}");
}

#[test]
fn check_for_a_foreign_target_skips_probing() {
    let target = if cfg!(target_arch = "aarch64") {
        "linux-x86_64"
    } else {
        "linux-aarch64"
    };
    let dir = fixture("target");
    let out = rospm()
        .current_dir(&dir)
        .args(["init", "--from-env"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let out = rospm()
        .current_dir(&dir)
        .args(["check", "--target", target, "--json"])
        .env("ROSPM_NO_NETWORK", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json(&out);
    assert_eq!(v["environment"]["probed"], false);
    assert!(v["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n.as_str().unwrap().contains("probing skipped")));
}

#[test]
fn target_repository_offline_is_unknown_and_strict_fails() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/minimal/rospm.toml");
    for strict in [false, true] {
        let mut cmd = rospm();
        cmd.args([
            "--manifest",
            example.to_str().unwrap(),
            "check",
            "--target",
            "aarch64",
            "--json",
        ])
        .env("ROSPM_NO_NETWORK", "1");
        if strict {
            cmd.arg("--strict");
        }
        let out = cmd.output().unwrap();
        assert_eq!(out.status.success(), !strict);
        let report = json(&out);
        assert_eq!(report["evaluated_platform"], "linux-aarch64");
        let items = report["repositories"]["items"].as_array().unwrap();
        assert!(!items.is_empty());
        assert!(items.iter().all(|item| item["status"] == "unknown"));
    }
}

#[test]
fn check_on_the_bundled_example_stays_green_without_ros() {
    // Mirrors the CI smoke step: `check` must succeed on a host without ROS.
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/minimal/rospm.toml");
    let out = rospm()
        .args(["--manifest", &example.to_string_lossy(), "check", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json(&out);
    assert_eq!(v["ok"], true);
    assert_eq!(v["environment"]["probed"], true);
}

#[test]
fn apply_dry_run_plans_with_a_mirror_without_probing_the_network() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/minimal/rospm.toml");
    let manifest = example.to_string_lossy().into_owned();

    // Default: official sources, no probe (dry-run must stay offline-safe).
    let out = rospm()
        .args(["--manifest", &manifest, "apply", "--dry-run"])
        .env_remove("ROSPM_MIRROR")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        // Host on another Ubuntu release: plan_apply refuses before anything else.
        assert!(
            stderr.contains("rospm does not install or upgrade Ubuntu"),
            "{stderr}"
        );
        return;
    }
    assert!(
        stdout.contains("# network: not probed (--dry-run)"),
        "{stdout}"
    );
    assert!(!stdout.contains("network check ("), "{stdout}");

    // Explicit mirror via flag and via ROSPM_MIRROR.
    let cases: [(&[&str], Option<&str>); 2] = [
        (&["apply", "--dry-run", "--mirror", "tuna"], None),
        (&["apply", "--dry-run"], Some("tuna")),
    ];
    for (args, env) in cases {
        let mut cmd = rospm();
        cmd.args(["--manifest", &manifest]).args(args);
        match env {
            Some(v) => cmd.env("ROSPM_MIRROR", v),
            None => cmd.env_remove("ROSPM_MIRROR"),
        };
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.contains("planning with the tuna sources"),
            "{stdout}"
        );
        assert!(
            stdout.contains("https://mirrors.tuna.tsinghua.edu.cn/ros2/ubuntu noble main"),
            "{stdout}"
        );
        assert!(stdout.contains("verify fingerprint C1CF6E31E6BADE8868B172B4F42ED6FBAB17C654"));
        assert!(stdout.contains(
            "ROSDISTRO_INDEX_URL=https://mirrors.tuna.tsinghua.edu.cn/rosdistro/index-v4.yaml"
        ));
        assert!(stdout.contains("dry-run: nothing executed"), "{stdout}");
    }

    // Unknown names are rejected up front.
    let out = rospm()
        .args([
            "--manifest",
            &manifest,
            "apply",
            "--dry-run",
            "--mirror",
            "sjtu",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let out = rospm()
        .args(["--manifest", &manifest, "apply", "--dry-run"])
        .env("ROSPM_MIRROR", "sjtu")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("ROSPM_MIRROR"));
}

// ---------------------------------------------------------------- i18n (P1.5)

#[test]
fn chinese_locale_localises_help_check_apply_and_errors() {
    let dir = fixture("zh");
    let config_home = enable_vcs_detection(&dir);

    let out = rospm_zh().arg("--help").output().unwrap();
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(
        help.contains("用法:") && help.contains("命令:") && help.contains("选项:"),
        "{help}"
    );
    assert!(!help.contains("Print help"), "{help}");
    let out = rospm_zh().args(["help", "build"]).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("参数:"));

    // init --from-env: detected / TODO lines and the drafted file's comments.
    let out = rospm_zh()
        .current_dir(&dir)
        .env("XDG_CONFIG_HOME", &config_home)
        .env("COLCON_DEFAULTS_FILE", dir.join("missing-defaults.yaml"))
        .args(["init", "--from-env"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("已探测") && stdout.contains("TODO "),
        "{stdout}"
    );
    let text = fs::read_to_string(dir.join("rospm.toml")).unwrap();
    assert!(text.contains("TODO") && has_cjk(&text), "{text}");
    // init --from-env selects the host's distro (e.g. Jazzy on Ubuntu 24.04).
    let manifest = rospm_core::manifest::Manifest::parse(&text, &dir.join("rospm.toml")).unwrap();

    // check: Chinese table, same exit codes as English.
    let out = rospm_zh()
        .current_dir(&dir)
        .env("XDG_CONFIG_HOME", &config_home)
        .arg("check")
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("清单有效") && stdout.contains("未导入"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("not ready") && !stdout.contains("MISSING"),
        "{stdout}"
    );
    let out = rospm_zh()
        .current_dir(&dir)
        .env("XDG_CONFIG_HOME", &config_home)
        .args(["check", "--strict"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("未就绪"));

    // --json: key names and enum values stay English, free text follows the language.
    let out = rospm_zh()
        .current_dir(&dir)
        .env("XDG_CONFIG_HOME", &config_home)
        .args(["check", "--json"])
        .output()
        .unwrap();
    let v = json(&out);
    let items = v["environment"]["items"].as_array().unwrap();
    let demos = items
        .iter()
        .find(|i| i["subject"] == "main: src/ros2/demos")
        .unwrap();
    assert_eq!(demos["status"], "missing");
    assert_eq!(demos["actual"], "未导入");

    // apply --dry-run: title, notes and the dry-run trailer are Chinese; commands are not.
    let out = rospm_zh()
        .current_dir(&dir)
        .args(["apply", "--dry-run"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("# 计划：apply") && stdout.contains("未执行任何步骤"),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "sudo apt-get install -y {}",
            manifest.ros_base_package()
        )),
        "{stdout}"
    );

    // Errors, plain and --json.
    let out = rospm_zh()
        .args(["check", "--manifest", "/nonexistent"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with("错误：") && stderr.contains("读写出错"),
        "{stderr}"
    );
    let out = rospm_zh()
        .args(["--manifest", "/nonexistent", "--json", "export"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let v = json(&out);
    assert_eq!(v["ok"], false);
    assert!(v["error"].as_str().unwrap().contains("尚未实现"), "{v}");
}

#[test]
fn language_overrides_reach_detection() {
    let manifest = "/nonexistent";
    let run = |c: &mut Command| {
        let out = c.args(["check", "--manifest", manifest]).output().unwrap();
        assert!(!out.status.success());
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    // Precedence itself is unit-tested in i18n.rs; this only checks the flag
    // and the variable reach `detect`.
    assert!(run(rospm_zh().arg("--lang=en")).starts_with("error:"));
    assert!(run(rospm().env("ROSPM_LANG", "zh")).starts_with("错误："));
    // English output stays English under C.
    assert!(run(&mut rospm()).starts_with("error: I/O error on /nonexistent"));
}

#[test]
fn init_flat_project_produces_a_buildable_workspace_path() {
    let dir = fixture("init-flat");
    fs::rename(dir.join("ws/src/my_pkg"), dir.join("my_pkg")).unwrap();
    fs::remove_dir_all(dir.join("ws")).unwrap();
    fs::remove_file(dir.join("main.repos")).unwrap();
    fs::create_dir(dir.join("my_pkg/src")).unwrap();
    let out = rospm()
        .current_dir(&dir)
        .args(["init", "--from-env", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let v = json(&out);
    assert_eq!(v["draft"]["workspaces"][0]["path"], ".");
    assert_eq!(v["draft"]["workspaces"][0]["packages"], 1);
    let manifest = fs::read_to_string(dir.join("rospm.toml")).unwrap();
    let parsed = rospm_core::manifest::Manifest::parse(&manifest, &dir.join("rospm.toml")).unwrap();
    assert!(parsed.workspaces["main"].sources.is_none());
    let out = rospm()
        .current_dir(&dir)
        .args(["build", "--dry-run"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains(&format!("cd {}/.", dir.display())));
    assert!(!dir.join("ws").exists());
}

#[test]
fn venv_flags_are_shared_and_conflict_with_explicit_conda() {
    for command in ["env", "shell", "build", "run"] {
        let help = rospm().args([command, "--help"]).output().unwrap();
        assert!(help.status.success());
        let text = String::from_utf8_lossy(&help.stdout);
        assert!(text.contains("--venv"));
        assert!(text.contains("--venv-path"));
        let conflict = rospm()
            .args([command, "--venv", "--venv-path", "/tmp/env"])
            .output()
            .unwrap();
        assert_eq!(conflict.status.code(), Some(2));
    }
    for flag in ["--conda-env", "--conda-prefix"] {
        let out = rospm()
            .args(["build", "--venv", flag, "other"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
    let dir = fixture("venv-missing");
    fs::write(
        dir.join("rospm.toml"),
        include_str!("../../rospm-core/tests/fixtures/minimal.toml"),
    )
    .unwrap();
    for command in ["env", "shell", "build", "run"] {
        let out = rospm()
            .current_dir(&dir)
            .args([command, "--venv"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(!dir.join(".venv").exists());
    }
}

#[test]
fn venv_diagnostics_report_missing_environment_in_json_without_creating_it() {
    let dir = fixture("venv-diagnostics");
    let manifest = include_str!("../../rospm-core/tests/fixtures/minimal.toml");
    fs::write(dir.join("rospm.toml"), manifest).unwrap();
    fs::write(dir.join("rospm.lock"), format!("schema_version = 1\ngenerated_at = \"test\"\nmanifest_sha256 = \"{}\"\n[provider]\nkind = \"native\"\n", rospm_core::lock::sha256_hex(manifest))).unwrap();
    for command in ["check", "verify", "doctor"] {
        for lang in ["en", "zh"] {
            let mut cmd = rospm();
            cmd.current_dir(&dir)
                .args(["--lang", lang, command, "--venv", "--json"]);
            if command == "doctor" {
                cmd.arg("--no-network");
            }
            if command == "check" {
                cmd.arg("--strict");
            }
            let out = cmd.output().unwrap();
            assert!(!out.status.success(), "{command}");
            let data = json(&out);
            let rows = data["environment"]["items"].as_array().unwrap();
            assert!(
                rows.iter()
                    .any(|row| row["area"] == "venv" && row["status"] == "missing"),
                "{data}"
            );
            assert!(!dir.join(".venv").exists());
            assert!(!dir.join(".rospm").exists());
        }
    }
    let out = rospm()
        .current_dir(&dir)
        .args(["check", "--venv", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success()); // check remains informational without --strict.
    assert_eq!(json(&out)["environment"]["ready"], false);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn venv_creation_help_is_localized_and_json_errors_are_single_documents() {
    for lang in ["en", "zh"] {
        let out = rospm()
            .args(["--lang", lang, "venv", "create", "--help"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("--uv") && text.contains("--dry-run"));
    }
    let dir = fixture("venv-create-no-manifest");
    let out = rospm()
        .current_dir(&dir)
        .args(["venv", "create", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(json(&out)["ok"], false);
    assert!(!dir.join(".venv").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn venv_install_requires_explicit_selection_and_input() {
    let dir = fixture("venv-install-input");
    fs::write(
        dir.join("rospm.toml"),
        include_str!("../../rospm-core/tests/fixtures/minimal.toml"),
    )
    .unwrap();
    fs::write(dir.join("requirements.txt"), "demo==1\n").unwrap();
    for args in [
        vec!["venv", "install", "--venv"],
        vec!["venv", "install", "-r", "requirements.txt", "--dry-run"],
        vec![
            "venv",
            "install",
            "--venv",
            "-r",
            "requirements.txt",
            "--dry-run",
        ],
        vec![
            "venv",
            "install",
            "--venv",
            "--venv-path",
            "other",
            "-r",
            "requirements.txt",
        ],
    ] {
        let out = rospm().current_dir(&dir).args(args).output().unwrap();
        assert!(!out.status.success());
        assert!(!dir.join(".venv").exists());
        assert!(!dir.join(".rospm").exists());
    }
    for lang in ["en", "zh"] {
        let out = rospm()
            .args(["--lang", lang, "venv", "install", "--help"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains("--venv") && text.contains("--requirements") && text.contains("--uv")
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn run_echoes_full_command_only_when_verbose() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture("run-output");
    fs::write(
        dir.join("rospm.toml"),
        include_str!("../../rospm-core/tests/fixtures/minimal.toml"),
    )
    .unwrap();
    fs::create_dir_all(dir.join("ws/install/my_pkg/lib/my_pkg")).unwrap();
    fs::write(dir.join("ws/install/setup.bash"), "").unwrap();
    let node = dir.join("ws/install/my_pkg/lib/my_pkg/talker");
    fs::write(&node, "").unwrap();
    fs::set_permissions(&node, fs::Permissions::from_mode(0o755)).unwrap();
    let bin = dir.join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("bash"), "#!/bin/sh\nprintf 'node-output\\n'\n").unwrap();
    fs::set_permissions(bin.join("bash"), fs::Permissions::from_mode(0o755)).unwrap();
    for verbosity in [None, Some("-v"), Some("-vv")] {
        let mut command = rospm();
        command.current_dir(&dir).env("PATH", &bin);
        if let Some(flag) = verbosity {
            command.arg(flag);
        }
        let out = command
            .args(["run", "my_pkg/talker", "--", "argument with spaces"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("Running my_pkg/talker"), "{stdout}");
        assert!(stdout.contains("node-output"), "{stdout}");
        assert_eq!(
            stdout.contains("argument with spaces"),
            verbosity.is_some(),
            "{stdout}"
        );
        assert_eq!(
            stdout.contains("--noprofile"),
            verbosity.is_some(),
            "{stdout}"
        );
    }
}

#[test]
fn managed_conda_path_round_trip_preserves_existing_bash_setup() {
    use rospm_core::{pixi::conda_platform, platform::Platform};
    use std::os::unix::fs::{symlink, PermissionsExt};

    let dir = fixture("conda-path");
    let data = dir.join("user's data");
    let platform = Platform::current().expect("supported platform");
    let table = include_str!("../../rospm-core/data/miniforge.toml")
        .parse::<toml_edit::DocumentMut>()
        .unwrap();
    let version = table["version"].as_str().unwrap();
    let prefix = data.join("rospm/conda").join(format!(
        "miniforge3-{}-{}",
        version,
        conda_platform(platform)
    ));
    let conda = prefix.join("bin/conda");
    let condabin = prefix.join("condabin");
    let marker = prefix.with_file_name(format!(
        "{}.ready",
        prefix.file_name().unwrap().to_str().unwrap()
    ));
    let rc = dir.join("bashrc");
    let login = dir.join(".bash_profile");
    let original = "conda() { printf 'external\\n'; }";
    let profile = ". ~/.bashrc\n";
    fs::write(&rc, original).unwrap();
    fs::set_permissions(&rc, fs::Permissions::from_mode(0o640)).unwrap();
    symlink(&rc, dir.join(".bashrc")).unwrap();
    fs::write(&login, profile).unwrap();

    let run = |verb| {
        rospm()
            .current_dir(&dir)
            .env("HOME", &dir)
            .env("SHELL", "/bin/bash")
            .env("XDG_DATA_HOME", &data)
            .args(["conda", verb, "--json"])
            .output()
            .unwrap()
    };
    let shell = |startup: &Path| {
        let out = Command::new("/bin/bash")
            .env("HOME", &dir)
            .env("PATH", "/usr/bin:/bin")
            .env_remove("BASH_ENV")
            .args([
                "--noprofile",
                "--norc",
                "-c",
                r#". "$1"; conda; printf '%s\n' "$PATH""#,
                "--",
            ])
            .arg(startup)
            .output()
            .unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    fs::create_dir_all(conda.parent().unwrap()).unwrap();
    fs::create_dir_all(&condabin).unwrap();
    fs::write(
        &conda,
        "#!/bin/sh\nprintf \"conda() { printf 'managed\\\\\\\\n'; }\\n\"\n",
    )
    .unwrap();
    fs::set_permissions(&conda, fs::Permissions::from_mode(0o755)).unwrap();
    let out = run("set-default");
    assert!(!out.status.success());
    assert_eq!(json(&out)["ok"], false);
    assert_eq!(fs::read_to_string(&rc).unwrap(), original);

    fs::write(
        &marker,
        table["installer"][&platform.to_string()]["sha256"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    for _ in 0..2 {
        let out = run("set-default");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(json(&out)["ok"], true);
    }
    for startup in [&rc, &login] {
        assert_eq!(
            shell(startup),
            format!("managed\n{}:/usr/bin:/bin\n", condabin.display())
        );
        assert_eq!(
            fs::read_to_string(startup)
                .unwrap()
                .matches("# >>> rospm conda >>>")
                .count(),
            1
        );
    }
    fs::remove_file(marker).unwrap(); // Stale configuration can still be removed.
    for _ in 0..2 {
        let out = run("remove-path");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(json(&out)["ok"], true);
    }
    assert_eq!(shell(&login), "external\n/usr/bin:/bin\n");
    assert_eq!(fs::read_to_string(&rc).unwrap(), original);
    assert_eq!(fs::read_to_string(&login).unwrap(), profile);
    assert_eq!(fs::read_link(dir.join(".bashrc")).unwrap(), rc);
    assert_eq!(
        fs::metadata(&rc).unwrap().permissions().mode() & 0o777,
        0o640
    );
    fs::remove_dir_all(dir).unwrap();
}
