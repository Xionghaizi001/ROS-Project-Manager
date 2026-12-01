//! Three horizontal regions: project title, workflow tabs, and page content.
use crate::{
    dashboard::Dashboard, pages, Action, InstallPage, Text, CONFIG_TAB, HELP_TAB, LOG_KEY,
    PROCESS_KEY,
};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

pub(crate) fn brand() -> Span<'static> {
    Span::styled("◆ rospm", Style::default().fg(Color::Cyan))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FooterAction {
    Logs,
    Select,
    Open,
    ChangeTab,
    ScrollUp,
    ScrollDown,
    Refresh,
    Install,
    Back,
    Quit,
    Build,
    Rebuild,
    Execute(Action),
    CreateProject,
    ScanProjects,
    RescanProjects,
    Confirm(bool),
    DeleteEnv,
}

pub(crate) fn footer_items(
    install_page: Option<&InstallPage>,
    selected: usize,
    has_project: bool,
    text: &Text,
) -> Vec<(String, FooterAction)> {
    if let Some(InstallPage::EditText(editor)) = install_page {
        let mut items = vec![(text.config.get("save_name").to_owned(), FooterAction::Open)];
        if editor.delete().is_some() {
            items.push((
                text.config.get("env_delete").to_owned(),
                FooterAction::DeleteEnv,
            ));
        }
        items.push((text.confirm_cancel.clone(), FooterAction::Back));
        return items;
    }
    if matches!(install_page, Some(InstallPage::CliHelp)) {
        return vec![
            (text.footer_scroll_up.clone(), FooterAction::ScrollUp),
            (text.footer_scroll_down.clone(), FooterAction::ScrollDown),
            (text.footer_back.clone(), FooterAction::Back),
        ];
    }
    let mut items = Vec::new();
    if selected != CONFIG_TAB || install_page.is_some() || has_project {
        items.extend([
            (text.footer_select.clone(), FooterAction::Select),
            (text.footer_open.clone(), FooterAction::Open),
        ]);
    }
    if install_page.is_none() {
        items.extend([
            (text.footer_tabs.clone(), FooterAction::ChangeTab),
            (text.footer_scroll_up.clone(), FooterAction::ScrollUp),
            (text.footer_scroll_down.clone(), FooterAction::ScrollDown),
        ]);
    }
    if !matches!(selected, 0 | HELP_TAB) || install_page.is_some() {
        items.push((text.footer_refresh.clone(), FooterAction::Refresh));
    }
    if let Some(page) = install_page {
        if page.can_install() {
            items.push((text.footer_install.clone(), FooterAction::Install));
        }
        items.push((text.footer_back.clone(), FooterAction::Back));
    } else {
        items.push((text.footer_quit.clone(), FooterAction::Quit));
    }
    items
}

fn action_items(
    selected: usize,
    has_project: bool,
    confirmation: bool,
    text: &Text,
) -> Vec<(String, FooterAction)> {
    if confirmation {
        return vec![
            (text.confirm_accept.clone(), FooterAction::Confirm(true)),
            (text.confirm_cancel.clone(), FooterAction::Confirm(false)),
        ];
    }
    match selected {
        0 if has_project => vec![(
            text.footer_rescan_projects.clone(),
            FooterAction::RescanProjects,
        )],
        0 => vec![
            (
                text.footer_create_project.clone(),
                FooterAction::CreateProject,
            ),
            (
                text.footer_scan_projects.clone(),
                FooterAction::ScanProjects,
            ),
        ],
        1 => vec![
            (
                text.footer_apply.clone(),
                FooterAction::Execute(Action::Apply),
            ),
            (
                text.footer_uninstall.clone(),
                FooterAction::Execute(Action::Uninstall),
            ),
            (
                text.footer_deps_check.clone(),
                FooterAction::Execute(Action::DepsCheck),
            ),
            (
                text.footer_deps_install.clone(),
                FooterAction::Execute(Action::DepsInstall),
            ),
        ],
        2 => vec![
            (text.footer_build.clone(), FooterAction::Build),
            (text.footer_rebuild.clone(), FooterAction::Rebuild),
        ],
        5 => vec![
            (
                text.footer_check.clone(),
                FooterAction::Execute(Action::Check),
            ),
            (
                text.footer_verify.clone(),
                FooterAction::Execute(Action::Verify),
            ),
        ],
        _ => Vec::new(),
    }
}

fn footer_spans(label: &str, accent: bool) -> Vec<Span<'static>> {
    let (key_bg, label_bg) = if accent {
        (Color::Rgb(220, 240, 242), Color::Cyan)
    } else {
        (Color::Rgb(225, 230, 234), Color::Rgb(175, 175, 175))
    };
    let style = |bg| Style::default().fg(Color::Black).bg(bg);
    let Some((key, label)) = label.split_once(' ') else {
        return vec![Span::styled(format!(" {label} "), style(label_bg))];
    };
    vec![
        Span::styled(format!(" {key} "), style(key_bg)),
        Span::styled(format!("{label} "), style(label_bg)),
    ]
}

fn log_button(text: &Text) -> Line<'static> {
    Line::from(footer_spans(&format!("{LOG_KEY} {}", text.logs), false))
}

pub(crate) fn footer_action_at(
    column: u16,
    width: u16,
    install_page: Option<&InstallPage>,
    selected: usize,
    has_project: bool,
    confirmation: bool,
    text: &Text,
) -> Option<FooterAction> {
    if column >= width {
        return None;
    }
    let log_width = log_button(text).width() as u16;
    if column < log_width {
        return (!confirmation).then_some(FooterAction::Logs);
    }
    let column = column - log_width;
    let width = width - log_width;
    let items = footer_items(install_page, selected, has_project, text);
    let measure = |label: &str| Span::raw(label).width() + 2;
    if confirmation || (install_page.is_none() && matches!(selected, 0 | 1 | 2 | 5)) {
        let left_width = items.iter().map(|(label, _)| measure(label)).sum::<usize>();
        let right_items = action_items(selected, has_project, confirmation, text);
        let right_width = right_items
            .iter()
            .map(|(label, _)| measure(label))
            .sum::<usize>();
        let column = usize::from(column);
        let right_start = usize::from(width).saturating_sub(right_width);
        if column >= right_start {
            let mut offset = right_start;
            for (label, action) in right_items {
                let end = offset + measure(&label);
                if (offset..end).contains(&column) {
                    return Some(action);
                }
                offset = end;
            }
        }
        if confirmation {
            return None;
        }
        if column < left_width {
            let mut offset = 0;
            for (label, action) in items {
                let end = offset + measure(&label);
                if (offset..end).contains(&column) {
                    return Some(action);
                }
                offset = end;
            }
        }
        return None;
    }
    let total = items.iter().map(|(label, _)| measure(label)).sum::<usize>();
    let start = (usize::from(width) / 2).saturating_sub(total / 2);
    let column = usize::from(column);
    if column < start {
        return None;
    }
    let mut offset = start;
    for (label, action) in items {
        let end = offset + measure(&label);
        if (offset..end).contains(&column) {
            return Some(action);
        }
        offset = end;
    }
    None
}

#[allow(clippy::too_many_arguments)] // Rendering borrows the event loop's separate UI state fields.
pub(crate) fn draw(
    frame: &mut ratatui::Frame<'_>,
    dashboard: Option<&Dashboard>,
    text: &Text,
    selected: usize,
    install_page: Option<&InstallPage>,
    scroll: &mut usize,
    focused: Option<usize>,
    process_count: Option<usize>,
    confirmation: Option<String>,
) {
    let text_editor = match install_page {
        Some(InstallPage::EditText(editor)) => Some(editor),
        _ => None,
    };
    let areas = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(frame.area());
    let counter = process_count.map(|count| process_counter(count, text));
    let header = Layout::horizontal([
        Constraint::Length(
            counter
                .as_ref()
                .map_or(10, |label| 8 + label.width() as u16),
        ),
        Constraint::Min(1),
        Constraint::Length(10),
    ])
    .split(areas[0]);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            brand(),
            Span::raw(" "),
            counter
                .unwrap_or_default()
                .style(Style::default().fg(Color::Black).bg(Color::Cyan)),
        ])),
        header[0],
    );
    frame.render_widget(
        Paragraph::new(dashboard.map(|d| d.project.as_str()).unwrap_or(&text.title))
            .alignment(Alignment::Center)
            .style(Style::default().add_modifier(Modifier::BOLD)),
        header[1],
    );
    let tabs = Layout::horizontal([Constraint::Ratio(1, 8); 8]).split(areas[1]);
    for (i, label) in text.tabs.iter().enumerate() {
        let style = if i == selected {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Rgb(175, 175, 175))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Rgb(215, 215, 215))
        };
        frame.render_widget(
            Paragraph::new(label.as_str())
                .alignment(Alignment::Center)
                .style(style),
            tabs[i],
        );
    }
    let content = areas[2];
    let block = Block::default()
        .borders(Borders::ALL)
        .title(match install_page {
            Some(InstallPage::Ros) => format!("{} / ROS", text.tabs[1]),
            Some(InstallPage::Conda { .. }) => format!("{} / {}", text.tabs[1], text.conda),
            Some(InstallPage::Components) => format!("{} / {}", text.tabs[1], text.components),
            Some(InstallPage::Detail { title, .. }) => format!("{} / {title}", text.tabs[selected]),
            Some(InstallPage::ScannedProjects(_)) => {
                format!("{} / {}", text.tabs[0], text.project_scan_title)
            }
            Some(InstallPage::Run(page)) => page.title(text),
            Some(InstallPage::DebugTool(tool) | InstallPage::DebugToolMissing { tool, .. }) => {
                format!("{} / {tool}", text.tabs[selected])
            }
            Some(InstallPage::Shell) => "Shell".into(),
            Some(InstallPage::Config(menu)) => {
                format!("{} / {}", text.tabs[selected], menu.title)
            }
            Some(InstallPage::EditText(_)) => text.tabs[selected].clone(),
            Some(InstallPage::CliHelp) => format!("{} / {}", text.tabs[HELP_TAB], text.cli_help),
            None => text.tabs[selected].clone(),
        });
    let inner = block.inner(content);
    frame.render_widget(block, content);
    let mut table_area = inner;
    if let Some(editor) = text_editor {
        let input_height = inner.height.min(1);
        table_area.height -= input_height;
        draw_text_input(
            frame,
            Rect::new(inner.x, table_area.bottom(), inner.width, input_height),
            editor,
        );
        if let Some(error) = &editor.error {
            let error_height = table_area.height.min(2);
            table_area.height -= error_height;
            frame.render_widget(
                Paragraph::new(error.as_str())
                    .style(Style::default().fg(Color::Red))
                    .wrap(Wrap { trim: true }),
                Rect::new(inner.x, table_area.bottom(), inner.width, error_height),
            );
        }
    }
    let rows = pages::rows(dashboard, text, selected, install_page);
    if !rows.is_empty() {
        crate::table::draw(frame, table_area, rows, text, scroll, focused);
    }
    let log_button = log_button(text);
    let footer_areas = Layout::horizontal([
        Constraint::Length(log_button.width() as u16),
        Constraint::Min(0),
    ])
    .split(areas[3]);
    frame.render_widget(Paragraph::new(log_button), footer_areas[0]);
    let navigation = footer_items(install_page, selected, dashboard.is_some(), text);
    let actions = (confirmation.is_some()
        || (install_page.is_none() && matches!(selected, 0 | 1 | 2 | 5)))
    .then(|| action_items(selected, dashboard.is_some(), confirmation.is_some(), text));
    draw_footer(
        frame,
        footer_areas[1],
        navigation.iter().map(|(label, _)| label.as_str()),
        actions
            .as_ref()
            .map(|items| items.iter().map(|(label, _)| label.as_str())),
    );
    if let Some(prompt) = confirmation {
        draw_popup(frame, content, &text.confirm_action, prompt);
    }
}

fn draw_text_input(frame: &mut ratatui::Frame<'_>, area: Rect, editor: &crate::config::TextEdit) {
    if area.is_empty() {
        return;
    }
    let (before, after) = editor.input();
    let label = Span::raw(format!("{}: ", editor.title));
    let label_width = label.width().min(usize::from(area.width.saturating_sub(3))) as u16;
    let mut input = area;
    input.x += label_width;
    input.width -= label_width;
    let style = Style::default().add_modifier(Modifier::REVERSED);
    frame.render_widget(
        Paragraph::new(label).style(style),
        Rect {
            width: label_width,
            ..area
        },
    );
    let mut start = before.len();
    let mut visible_width = 0;
    for (index, ch) in before.char_indices().rev() {
        visible_width += Span::raw(&before[index..index + ch.len_utf8()]).width();
        if visible_width >= usize::from(input.width) {
            break;
        }
        start = index;
    }
    let before = &before[start..];
    frame.render_widget(
        Paragraph::new(Line::from(vec![Span::raw(before), Span::raw(after)])).style(style),
        input,
    );
    frame.set_cursor_position((input.x + Span::raw(before).width() as u16, input.y));
}

pub(crate) fn draw_popup(frame: &mut ratatui::Frame<'_>, area: Rect, title: &str, body: String) {
    let popup = confirmation_area(area);
    if popup.width > 0 && popup.height > 0 {
        frame.render_widget(Clear, popup);
        let block = Block::default()
            .borders(Borders::ALL)
            .style(Style::default().fg(Color::Black).bg(Color::White))
            .border_style(Style::default().fg(Color::Blue).bg(Color::White))
            .title(title);
        let inner = block.inner(popup);
        frame.render_widget(block, popup);
        frame.render_widget(
            Paragraph::new(body)
                .style(Style::default().fg(Color::Black).bg(Color::White))
                .wrap(Wrap { trim: false }),
            inner,
        );
    }
}

pub(crate) fn confirmation_area(area: Rect) -> Rect {
    let width = area.width.saturating_sub(2).min(76);
    let height = area.height.saturating_sub(2).min(8);
    if width < 4 || height < 3 {
        return Rect::default();
    }
    Rect::new(
        area.right().saturating_sub(width + 1),
        area.bottom().saturating_sub(height + 1),
        width,
        height,
    )
}

pub(crate) fn page_content_area(area: Rect) -> Rect {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(area)[2]
}

pub(crate) fn draw_footer<'a>(
    frame: &mut ratatui::Frame<'_>,
    mut area: Rect,
    navigation: impl Iterator<Item = &'a str>,
    actions: Option<impl Iterator<Item = &'a str>>,
) {
    let style = Style::default().bg(Color::Rgb(32, 35, 39));
    let split = actions.is_some();
    if let Some(actions) = actions {
        let actions = Line::from_iter(actions.flat_map(|label| footer_spans(label, true)));
        let action_width = area.width.min(actions.width() as u16);
        area.width -= action_width;
        let action_area = Rect::new(area.right(), area.y, action_width, area.height);
        frame.render_widget(Paragraph::new(actions).style(style), action_area);
    }
    let navigation = Line::from_iter(navigation.flat_map(|label| footer_spans(label, !split)));
    let alignment = if split || navigation.width() > usize::from(area.width) {
        Alignment::Left
    } else {
        Alignment::Center
    };
    frame.render_widget(
        Paragraph::new(navigation).alignment(alignment).style(style),
        area,
    );
}

fn process_counter(count: usize, text: &Text) -> Span<'static> {
    Span::raw(format!("[{count}] {PROCESS_KEY} {}", text.run_processes))
}

pub(crate) fn process_counter_at(column: u16, width: u16, count: usize, text: &Text) -> bool {
    (8..width.min(8 + process_counter(count, text).width() as u16)).contains(&column)
}

pub(crate) fn table_area(area: ratatui::layout::Rect) -> ratatui::layout::Rect {
    Block::default()
        .borders(Borders::ALL)
        .inner(page_content_area(area))
}

#[cfg(test)]
#[path = "../tests/unit/name_input.rs"]
mod name_input_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_counter_advertises_shortcut_and_matches_click_area() {
        let text = Text {
            run_processes: "进程管理".into(),
            ..Text::default()
        };
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 10)).unwrap();
        terminal
            .draw(|frame| draw(frame, None, &text, 0, None, &mut 0, None, Some(0), None))
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(12, 0)].symbol(), "p");
        assert_eq!(buffer[(20, 0)].symbol(), "理");
        assert!(process_counter_at(21, 80, 0, &text));
        assert!(!process_counter_at(22, 80, 0, &text));
    }

    #[test]
    fn confirmation_overlay_is_large_and_anchored_to_content_bottom_right() {
        let text = Text {
            confirm_action: "确认执行".into(),
            confirm_accept: "Enter 确认".into(),
            confirm_cancel: "Esc 取消".into(),
            ..Text::default()
        };
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        terminal
            .draw(|frame| {
                draw(
                    frame,
                    None,
                    &text,
                    0,
                    None,
                    &mut 0,
                    None,
                    None,
                    Some("确认执行 a 准备环境".into()),
                )
            })
            .unwrap();
        let popup = confirmation_area(Rect::new(0, 2, 100, 17));
        let buffer = terminal.backend().buffer();
        assert_eq!(popup.width, 76);
        assert_eq!(popup.height, 8);
        assert_eq!(popup.right(), 99);
        assert_eq!(popup.bottom(), 18);
        assert_eq!(buffer[(popup.x, popup.y)].symbol(), "┌");
        assert_eq!(buffer[(popup.x + 1, popup.y + 1)].symbol(), "确");
        assert_eq!(buffer[(popup.x + 1, popup.y + 1)].fg, Color::Black);
        assert_eq!(buffer[(popup.x + 1, popup.y + 1)].bg, Color::White);
    }

    #[test]
    fn confirmation_replaces_the_right_footer_menu() {
        let text = Text {
            logs: "日志".into(),
            confirm_accept: "Enter 确认".into(),
            confirm_cancel: "Esc 取消".into(),
            ..Text::default()
        };
        let actions = action_items(1, false, true, &text);
        assert_eq!(
            actions
                .iter()
                .map(|(_, action)| *action)
                .collect::<Vec<_>>(),
            [FooterAction::Confirm(true), FooterAction::Confirm(false)]
        );
        let log_width = log_button(&text).width();
        let right_width = actions
            .iter()
            .map(|(label, _)| Span::raw(label).width() + 2)
            .sum::<usize>();
        let right_start = log_width + 100 - log_width - right_width;
        let page = InstallPage::DebugToolMissing {
            tool: "rqt",
            package: "ros-humble-rqt".into(),
            install: false,
        };
        assert_eq!(
            footer_action_at(right_start as u16 + 1, 100, None, 1, false, true, &text,),
            Some(FooterAction::Confirm(true))
        );
        assert_eq!(
            footer_action_at(
                (right_start + Span::raw(&actions[0].0).width() + 2) as u16 + 1,
                100,
                Some(&page),
                crate::DEBUG_TAB,
                false,
                true,
                &text,
            ),
            Some(FooterAction::Confirm(false))
        );
    }

    #[test]
    fn footer_hit_testing_uses_rendered_width_for_chinese_labels() {
        let text = Text {
            logs: "日志".into(),
            footer_select: "↑↓ 选择".into(),
            footer_open: "Enter 打开".into(),
            footer_tabs: "←→ 切页".into(),
            footer_scroll_up: "PgUp ↑".into(),
            footer_scroll_down: "PgDn ↓".into(),
            footer_refresh: "r 刷新".into(),
            footer_build: "b 编译".into(),
            footer_rebuild: "B 重新编译".into(),
            footer_apply: "a 准备环境".into(),
            footer_uninstall: "u 卸载".into(),
            footer_check: "c 检查".into(),
            footer_verify: "v 验证".into(),
            footer_deps_check: "d 检查依赖".into(),
            footer_deps_install: "D 安装依赖".into(),
            footer_create_project: "n 创建项目".into(),
            footer_scan_projects: "s 扫描项目".into(),
            footer_rescan_projects: "r 重新扫描项目".into(),
            footer_quit: "q 退出".into(),
            ..Text::default()
        };
        let items = footer_items(None, 3, true, &text);
        let total = items
            .iter()
            .map(|(label, _)| Span::raw(label.as_str()).width() + 2)
            .sum::<usize>();
        let log_width = 8;
        let start = log_width + (100 - log_width) / 2 - total / 2;
        assert_eq!(
            footer_action_at(start as u16 + 1, 100, None, 3, false, false, &text),
            Some(FooterAction::Select)
        );
        assert_eq!(
            footer_action_at((start + total) as u16, 100, None, 3, false, false, &text),
            None
        );
        let build_width = action_items(2, false, false, &text)
            .iter()
            .map(|(label, _)| Span::raw(label.as_str()).width() + 2)
            .sum::<usize>();
        assert_eq!(
            footer_action_at(
                (100 - build_width) as u16 + 1,
                100,
                None,
                2,
                false,
                false,
                &text
            ),
            Some(FooterAction::Build)
        );
        let install_width = action_items(1, false, false, &text)
            .iter()
            .map(|(label, _)| Span::raw(label.as_str()).width() + 2)
            .sum::<usize>();
        assert_eq!(
            footer_action_at(
                (100 - install_width) as u16 + 1,
                100,
                None,
                1,
                false,
                false,
                &text,
            ),
            Some(FooterAction::Execute(Action::Apply))
        );
        let project_width = action_items(0, false, false, &text)
            .iter()
            .map(|(label, _)| Span::raw(label.as_str()).width() + 2)
            .sum::<usize>();
        assert_eq!(
            footer_action_at(
                (100 - project_width) as u16 + 1,
                100,
                None,
                0,
                false,
                false,
                &text,
            ),
            Some(FooterAction::CreateProject)
        );
        assert_eq!(
            action_items(0, true, false, &text)
                .iter()
                .map(|(_, action)| *action)
                .collect::<Vec<_>>(),
            [FooterAction::RescanProjects]
        );
        assert_eq!(
            footer_action_at(log_width as u16 + 1, 100, None, 2, false, false, &text),
            Some(FooterAction::Select)
        );
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 10)).unwrap();
        terminal
            .draw(|frame| draw(frame, None, &text, 2, None, &mut 0, None, None, None))
            .unwrap();
        assert_eq!(
            terminal.backend().buffer()[((100 - build_width) as u16, 9)].bg,
            Color::Rgb(220, 240, 242)
        );
        assert_eq!(
            terminal.backend().buffer()[((100 - build_width + 3) as u16, 9)].bg,
            Color::Cyan
        );
        let cli_help = InstallPage::CliHelp;
        for (width, tab, page) in [
            (100, 0, None),
            (100, 1, None),
            (50, 1, None),
            (100, 3, None),
            (100, HELP_TAB, Some(&cli_help)),
        ] {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 10)).unwrap();
            terminal
                .draw(|frame| draw(frame, None, &text, tab, page, &mut 0, None, None, None))
                .unwrap();
            let buffer = terminal.backend().buffer();
            assert_eq!(buffer[(1, 9)].symbol(), "l");
            assert_eq!(buffer[(3, 9)].symbol(), "日");
            assert_eq!(buffer[(5, 9)].symbol(), "志");
            assert_eq!(buffer[(width - 4, 0)].symbol(), " ");
            if tab == 1 {
                let action_start = width
                    .saturating_sub(install_width as u16)
                    .max(log_width as u16);
                assert_eq!(buffer[(action_start + 1, 9)].symbol(), "a");
                assert_eq!(
                    footer_action_at(action_start + 1, width, page, tab, false, false, &text),
                    Some(FooterAction::Execute(Action::Apply))
                );
            }
            for column in 0..log_width as u16 {
                assert_eq!(
                    footer_action_at(column, width, page, tab, false, false, &text),
                    Some(FooterAction::Logs)
                );
            }
            assert_ne!(
                footer_action_at(log_width as u16, width, page, tab, false, false, &text),
                Some(FooterAction::Logs)
            );
        }
    }
}
