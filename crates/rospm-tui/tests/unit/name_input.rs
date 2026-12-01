use super::*;
use ratatui::{backend::TestBackend, Terminal};

#[test]
fn name_input_stays_inside_the_border_with_a_visible_cursor() {
    let text = Text {
        confirm_cancel: "Esc Cancel".into(),
        ..Text::default()
    };
    let name = "项目名称".repeat(12);
    let source = format!("schema_version = 1\nenvironment.provider = 'native'\n[project]\nname = '{name}'\nros_distro = 'jazzy'\nplatforms = ['linux-x86_64']\n[workspaces.main]\npath = '.'\n");
    let path = std::path::Path::new(rospm_core::manifest::MANIFEST_FILE);
    let manifest = rospm_core::manifest::Manifest::parse(&source, path).unwrap();
    let editor = crate::config::Config::new(&source, &manifest, &text)
        .edit_text(crate::config::NAME, &text)
        .unwrap();
    let page = InstallPage::EditText(editor);
    let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
    terminal
        .draw(|frame| {
            draw(
                frame,
                None,
                &text,
                CONFIG_TAB,
                Some(&page),
                &mut 0,
                None,
                None,
                None,
            );
        })
        .unwrap();
    let cursor = terminal.get_cursor_position().unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(0, 9)].symbol(), "│");
    assert_eq!(buffer[(1, 9)].symbol(), "N");
    assert!(buffer[(1, 9)].modifier.contains(Modifier::REVERSED));
    assert!(buffer[(38, 9)].modifier.contains(Modifier::REVERSED));
    assert_eq!(buffer[(39, 9)].symbol(), "│");
    assert_eq!(buffer[(1, 10)].symbol(), "─");
    assert_eq!(cursor.y, 9);
    assert!((37..39).contains(&cursor.x));
    assert!((0..40).any(|column| {
        footer_action_at(column, 40, Some(&page), CONFIG_TAB, true, false, &text)
            == Some(FooterAction::Open)
            && buffer[(column, 11)].symbol() == "E"
    }));
}
