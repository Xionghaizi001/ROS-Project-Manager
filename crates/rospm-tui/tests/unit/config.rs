use super::*;
use std::path::Path;

const INLINE: &str = r#"schema_version = 1
project.name = "demo"
environment = { provider = "native", native = { ubuntu = "24.04", ros_base = 'ros-jazzy-desktop' } } # keep this
project.ros_distro = "jazzy"
project.platforms = ["linux-x86_64", "linux-aarch64"]

[dependencies.rosdep]
enabled = false # rosdep setting

[workspaces."robot.arm"]
path = "ws"

[workspaces.tools]
path = "tools"
colcon = { mixins = ["release"] }

[editor]

[workspaces."robot.arm".colcon]
build_args = ["--symlink-install"]
"#;

fn config(contents: &str) -> Config {
    let manifest = Manifest::parse(contents, Path::new(MANIFEST_FILE)).unwrap();
    Config::new(contents, &manifest, &Text::default())
}

#[test]
fn config_use_readable_labels_and_group_colcon_by_workspace() {
    let config = config(INLINE);
    assert_eq!(
        config
            .rows
            .iter()
            .map(|(row, _)| (row.cells[0].as_str(), row.cells[2].as_str()))
            .collect::<Vec<_>>(),
        [
            ("Manifest version", "1"),
            ("Name", "demo"),
            ("Environment", ""),
            ("Environment provider", "native"),
            ("Native environment", ""),
            ("Ubuntu version", "24.04"),
            ("ROS base package", "Desktop (ros-jazzy-desktop)"),
            ("ROS distribution", "jazzy"),
            ("Target platforms", "linux-x86_64, linux-aarch64"),
            ("rosdep", ""),
            ("Enable rosdep", "Disabled"),
            ("Workspace robot.arm", ""),
            ("Workspace path", "ws"),
            ("Build arguments", "--symlink-install"),
            ("Workspace tools", ""),
            ("Workspace path", "tools"),
            ("colcon mixins", "release"),
            ("Editor integration", ""),
            ("VS Code", "Disabled"),
            ("CLion", "Disabled"),
            (
                "Generate IDE configuration",
                "Enable VS Code or CLion to generate source indexing configuration."
            ),
            ("Conda environment", ""),
            ("Environment name", ""),
            ("Environment variables", ""),
            ("New", ""),
        ]
    );
}

#[test]
fn editor_flags_can_be_enabled_in_manifests_without_an_editor_table() {
    let contents = INLINE.replace("[editor]\n\n", "");
    let config = config(&contents);
    let text = Text::default();
    for (label, expected) in [("VS Code", VSCODE), ("CLion", CLION)] {
        assert!(config.rows.iter().any(|(row, field)| {
            row.cells[0] == label && row.selectable && *field == Some(expected)
        }));
        let menu = config.menu(expected, &text).unwrap();
        assert_eq!(menu.active, Some(1));
        let saved = menu.change(0).unwrap().edit().unwrap();
        assert!(saved.contains(&format!("[editor]\n{} = true", expected.path[1])));
    }
    assert!(config
        .rows
        .iter()
        .any(|(row, field)| { row.selectable && *field == Some(GENERATE_EDITOR) }));
}

#[test]
fn name_editor_updates_the_manifest_without_preparing_the_environment() {
    let text = Text::default();
    let mut editor = config(INLINE).edit_text(NAME, &text).unwrap();
    assert_eq!(editor.change().edit().unwrap(), INLINE);
    editor.edit_key(KeyEvent::from(KeyCode::Home));
    editor.edit_key(KeyEvent::from(KeyCode::Char('新')));
    editor.edit_key(KeyEvent::from(KeyCode::Left));
    editor.edit_key(KeyEvent::from(KeyCode::Delete));
    editor.edit_key(KeyEvent::from(KeyCode::Char('名')));
    let change = editor.change();
    assert!(!change.requires_apply());
    let updated = change.edit().unwrap();
    let manifest = Manifest::parse(&updated, Path::new(MANIFEST_FILE)).unwrap();
    assert_eq!(manifest.project.name, "名demo");
    assert_eq!(updated.replacen("名demo", "demo", 1), INLINE);
}

#[test]
fn distro_menu_updates_native_defaults_and_preserves_comments() {
    let config = config(INLINE);
    let menu = config.menu(DISTRO, &Text::default()).unwrap();
    assert!(menu.change(menu.active.unwrap()).is_none());
    let change = menu.change(0).unwrap();
    assert!(change.requires_apply());
    let updated = change.edit().unwrap();
    assert!(updated.contains("# keep this"));
    let manifest = Manifest::parse(&updated, Path::new(MANIFEST_FILE)).unwrap();
    assert_eq!(manifest.project.ros_distro, RosDistro::Humble);
    assert_eq!(manifest.ubuntu(), "22.04");
    assert_eq!(manifest.ros_base_package(), "ros-humble-desktop");
}

#[test]
fn native_base_can_be_added_and_reset_in_existing_manifest_layouts() {
    for environment in [
        "[environment]\nprovider = 'native'\n",
        "environment = { provider = 'native' }\n",
        "environment.provider = 'native'\n",
    ] {
        let contents = format!("schema_version = 1\n{environment}[project]\nname = 'demo'\nros_distro = 'jazzy'\nplatforms = ['linux-x86_64']\n[workspaces.main]\npath = '.'\n");
        let config_before = config(&contents);
        assert!(config_before
            .rows
            .iter()
            .any(|(_, field)| *field == Some(BASE)));
        let menu = config_before.menu(BASE, &Text::default()).unwrap();
        assert_eq!(menu.active, Some(0));
        let changed = menu.change(2).unwrap().edit().unwrap();
        let config_saved = config(&changed);
        let menu = config_saved.menu(BASE, &Text::default()).unwrap();
        assert_eq!(menu.active, Some(2));
        let reset = menu.change(0).unwrap().edit().unwrap();
        assert_eq!(
            config(&reset).menu(BASE, &Text::default()).unwrap().active,
            Some(0)
        );
    }
}

#[test]
fn optional_components_are_edited_as_comma_separated_lists() {
    let contents = format!("{INLINE}\n[dependencies]\napt = [\"curl\"] # keep apt\npip = []\n");
    let config = config(&contents);
    for path in [&["dependencies", "apt"][..], &["dependencies", "pip"]] {
        assert!(config
            .rows
            .iter()
            .any(|(row, field)| field.is_some_and(|f| f.path == path) && row.cells[1] == "✎"));
    }
    let apt = EDITABLE[3];
    assert_eq!(apt.path, ["dependencies", "apt"]);
    let mut editor = config.edit_text(apt, &Text::default()).unwrap();
    assert_eq!(editor.input(), ("curl", ""));
    for ch in ", gdb,,  ros-jazzy-rviz2 ,".chars() {
        editor.edit_key(KeyEvent::from(KeyCode::Char(ch)));
    }
    let change = editor.change();
    assert!(!change.requires_apply());
    let updated = change.edit().unwrap();
    assert!(updated.contains("# keep apt"));
    let manifest = Manifest::parse(&updated, Path::new(MANIFEST_FILE)).unwrap();
    assert_eq!(
        manifest.dependencies.apt,
        ["curl", "gdb", "ros-jazzy-rviz2"]
    );

    let pip = EDITABLE[4];
    let mut editor = config.edit_text(pip, &Text::default()).unwrap();
    for ch in "numpy>=1.26, rich[jupyter]==13.7".chars() {
        editor.edit_key(KeyEvent::from(KeyCode::Char(ch)));
    }
    let updated = editor.change().edit().unwrap();
    let manifest = Manifest::parse(&updated, Path::new(MANIFEST_FILE)).unwrap();
    assert_eq!(
        manifest.dependencies.pip,
        ["numpy>=1.26", "rich[jupyter]==13.7"]
    );

    for (field, input) in [
        (pip, "../evil"),
        (pip, "/etc/passwd"),
        (pip, "pkg @ file:///tmp/x"),
        (pip, "-e ."),
        (pip, "git+https://example.com/x.git"),
        (apt, "-oDPkg::Pre-Invoke::=touch /tmp/pwn"),
        (apt, "../evil"),
    ] {
        let mut editor = config.edit_text(field, &Text::default()).unwrap();
        editor.edit_key(KeyEvent::from(KeyCode::End));
        for _ in 0..64 {
            editor.edit_key(KeyEvent::from(KeyCode::Backspace));
        }
        for ch in input.chars() {
            editor.edit_key(KeyEvent::from(KeyCode::Char(ch)));
        }
        let updated = editor.change().edit().unwrap();
        assert!(
            Manifest::parse(&updated, Path::new(MANIFEST_FILE)).is_err(),
            "{input}"
        );
    }
}

#[test]
fn quoted_list_items_keep_their_commas() {
    assert_eq!(
        split_list(" 'numpy>=1.26,<2', rich ,, '' , 'a,b'"),
        ["numpy>=1.26,<2", "rich", "a,b"]
    );
    // Unpaired quotes stay in the item so validation rejects it.
    assert_eq!(split_list("'numpy, rich"), ["'numpy, rich"]);
    assert_eq!(split_list("ok, bad'"), ["ok", "bad'"]);

    let contents = format!("{INLINE}\n[dependencies]\npip = [\"numpy>=1.26,<2\", \"rich\"]\n");
    let config = config(&contents);
    let pip = EDITABLE[4];
    let editor = config.edit_text(pip, &Text::default()).unwrap();
    assert_eq!(editor.input().0, "'numpy>=1.26,<2', rich");
    let updated = editor.change().edit().unwrap();
    let manifest = Manifest::parse(&updated, Path::new(MANIFEST_FILE)).unwrap();
    assert_eq!(manifest.dependencies.pip, ["numpy>=1.26,<2", "rich"]);

    for input in ["'numpy, rich", "'../a,b'", "'x,y' z'"] {
        let mut editor = config.edit_text(pip, &Text::default()).unwrap();
        for _ in 0..64 {
            editor.edit_key(KeyEvent::from(KeyCode::Backspace));
        }
        for ch in input.chars() {
            editor.edit_key(KeyEvent::from(KeyCode::Char(ch)));
        }
        let updated = editor.change().edit().unwrap();
        assert!(
            Manifest::parse(&updated, Path::new(MANIFEST_FILE)).is_err(),
            "{input}"
        );
    }
}

fn type_text(editor: &mut TextEdit, input: &str) {
    editor.edit_key(KeyEvent::from(KeyCode::End));
    for _ in 0..64 {
        editor.edit_key(KeyEvent::from(KeyCode::Backspace));
    }
    for ch in input.chars() {
        editor.edit_key(KeyEvent::from(KeyCode::Char(ch)));
    }
}

fn env_field(config: &Config, label: &str) -> Field {
    config
        .rows
        .iter()
        .find(|(row, _)| row.cells[0] == label)
        .and_then(|(_, field)| *field)
        .unwrap()
}

#[test]
fn env_variables_can_be_created_by_name_or_assignment_and_then_edited() {
    let text = Text::default();
    for (contents, input, expected) in [
        (INLINE.to_owned(), "ROS_DOMAIN_ID=\"42\"", "42"),
        (
            format!("{INLINE}\n[env]\nA = \"1\" # env note\n"),
            " B = x y ",
            "x y",
        ),
        (format!("env = {{ A = \"1\" }}\n{INLINE}"), "B", ""),
        (format!("{INLINE}\n[env]\n"), "B=\"a=\"b\"\"", "a=\"b\""),
    ] {
        let config = config(&contents);
        let mut editor = config.edit_text(env_field(&config, "New"), &text).unwrap();
        type_text(&mut editor, input);
        let change = editor.change();
        assert!(!change.requires_apply());
        let updated = change.edit().unwrap();
        let manifest = Manifest::parse(&updated, Path::new(MANIFEST_FILE)).unwrap();
        let (name, value) = manifest.env.last().unwrap();
        assert_eq!(
            (name.as_str(), value.as_str()),
            (input.split('=').next().unwrap().trim(), expected),
            "{input}"
        );
        if contents.contains("# env note") {
            assert!(updated.contains("A = \"1\" # env note"), "{updated}");
        }

        // The saved variable is listed after the existing ones, before "New", and its value is editable.
        let config = self::config(&updated);
        let labels: Vec<_> = config
            .rows
            .iter()
            .map(|(row, _)| row.cells[0].as_str())
            .collect();
        let at = labels.iter().position(|label| label == name).unwrap();
        assert_eq!(labels[at + 1], "New");
        let mut editor = config.edit_text(env_field(&config, name), &text).unwrap();
        assert_eq!(editor.title, *name);
        assert_eq!(editor.input().0, value);
        type_text(&mut editor, "v2");
        let updated = editor.change().edit().unwrap();
        let manifest = Manifest::parse(&updated, Path::new(MANIFEST_FILE)).unwrap();
        assert_eq!(manifest.env[name.as_str()], "v2");
    }

    let config = config(&format!("{INLINE}\n[env]\nA = \"1\"\n"));
    let new = env_field(&config, "New");
    let mut editor = config.edit_text(new, &text).unwrap();
    type_text(&mut editor, "A=2");
    let error = editor.change().edit().unwrap_err().to_string();
    assert!(error.contains("A already exists"), "{error}");
    for bad in ["", "1BAD", "A B=1", "AMENT_PREFIX_PATH=/x", "X;curl=1"] {
        type_text(&mut editor, bad);
        let updated = editor.change().edit().unwrap();
        assert!(
            Manifest::parse(&updated, Path::new(MANIFEST_FILE)).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn env_variables_are_deleted_from_the_footer_after_confirmation() {
    let text = Text::default();
    let footer = |editor: TextEdit| {
        let page = crate::InstallPage::EditText(editor);
        crate::view::footer_items(Some(&page), crate::navigation::CONFIG_TAB, true, &text)
            .into_iter()
            .any(|(_, action)| action == crate::view::FooterAction::DeleteEnv)
    };
    for contents in [
        format!("{INLINE}\n[env]\nA = \"1\" # env note\nB = \"2\"\n"),
        format!("env = {{ A = \"1\", B = \"2\" }}\n{INLINE}"),
        format!("env.A = \"1\"\nenv.B = \"2\"\n{INLINE}"),
    ] {
        let config = config(&contents);
        let editor = config.edit_text(env_field(&config, "A"), &text).unwrap();
        let change = editor.delete().unwrap();
        assert!(change.deletes());
        let pending = crate::actions::PendingConfirmation::SaveConfig(Box::new(change));
        assert!(pending.requires_confirmation());
        assert!(
            pending.prompt(&text).contains(" A "),
            "{}",
            pending.prompt(&text)
        );
        let crate::actions::PendingConfirmation::SaveConfig(change) = pending else {
            unreachable!()
        };
        let updated = change.edit().unwrap();
        let manifest = Manifest::parse(&updated, Path::new(MANIFEST_FILE)).unwrap();
        assert_eq!(manifest.env.keys().collect::<Vec<_>>(), ["B"], "{updated}");
        assert!(!updated.contains("env note"));
        assert!(footer(editor));
    }

    // Only existing variables can be deleted.
    let config = config(INLINE);
    for field in [env_field(&config, "New"), NAME] {
        let editor = config.edit_text(field, &text).unwrap();
        assert!(editor.delete().is_none());
        assert!(!footer(editor));
    }
}
