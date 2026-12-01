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
        ]
    );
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
