use super::*;
use rospm_core::worker::TaskSnapshot;

fn waiting_task() -> RunStatus {
    RunStatus {
        id: "saved-task".into(),
        target: "task/saved-task".into(),
        task: true,
        task_connected: true,
        background: true,
        shell: false,
        last_command: None,
        pid: None,
        suspended: false,
        output_fd: None,
        exit: None,
        task_snapshot: Some(TaskSnapshot {
            task_id: "saved-task".into(),
            state: TaskState::WaitingConfirmation,
            step: 2,
            total_steps: Some(3),
            log_cursor: 4,
            result: None,
        }),
    }
}

#[test]
fn created_task_keeps_its_identity_and_controls_when_the_process_list_refreshes() {
    let text = Text {
        task_attach: "Continue".into(),
        task_cancel: "Cancel".into(),
        ..Text::default()
    };
    let mut page = Page::task("/submitted".into(), "saved-task".into());
    let mut focus = Some(1);
    assert_eq!(page.rows(&text)[0].cells[0], "task/saved-task");
    assert_eq!(page.rows(&text)[1].cells[0], "Continue");
    assert_eq!(page.rows(&text)[2].cells[0], "Cancel");
    assert_eq!(page.take_task_attach(), None);
    let process = waiting_task();
    let mut other = process.clone();
    other.id = "another-task".into();
    page.refresh(&[other, process.clone()], None, &mut focus, &text);
    assert_eq!(page.focused_process(focus), Some(&process));
    page.activate(2);
    assert!(matches!(
        page,
        Page::Processes {
            signal: Some(RunSignal::Terminate),
            ..
        }
    ));
    let mut completed = process;
    completed.exit = Some(RunExit::Code(0));
    completed.task_snapshot.as_mut().unwrap().state = TaskState::Succeeded;
    page.refresh(std::slice::from_ref(&completed), None, &mut focus, &text);
    assert_eq!(page.focused_process(focus), Some(&completed));
    assert_eq!(focus, None);
    assert_eq!(page.rows(&text).len(), 1);
}

#[test]
fn shell_return_preserves_process_controls_and_hides_after_exit() {
    let text = Text {
        shell_attach: "Return to Shell".into(),
        shell_last_command: "Last command".into(),
        run_terminate: "Terminate".into(),
        run_kill: "Kill".into(),
        run_suspend: "Suspend".into(),
        run_resume: "Resume".into(),
        ..Text::default()
    };
    for shell in [false, true] {
        let mut process = RunStatus {
            id: "process".into(),
            target: "process".into(),
            background: false,
            task: false,
            task_snapshot: None,
            task_connected: false,
            shell,
            last_command: shell.then(|| "echo 中文;\ntrue\u{1b}".into()),
            pid: Some(42),
            suspended: false,
            output_fd: None,
            exit: None,
        };
        let mut page = Page::processes("/submitted".into(), vec![process.clone()], None);
        assert_eq!(page.activate(1), Some(1));
        let offset = usize::from(shell);
        let rows = page.rows(&text);
        assert_eq!(rows.len(), 4 + offset);
        if shell {
            assert!(rows[0].cells[2].ends_with("Last command: echo 中文; true "));
            assert_eq!(rows[1].cells[0], "Return to Shell");
            assert!(rows[1].selectable);
            page.activate(1);
            assert!(page.take_shell_attach());
            assert!(!page.take_shell_attach());
            assert!(matches!(page, Page::Processes { signal: None, .. }));
        }
        for (row, label, expected) in [
            (1, "Terminate", RunSignal::Terminate),
            (2, "Kill", RunSignal::Kill),
            (3, "Suspend", RunSignal::Suspend),
        ] {
            assert_eq!(rows[row + offset].cells[0], label);
            page.activate(row + offset);
            assert!(!page.take_shell_attach());
            assert_eq!(page.take_task_attach(), None);
            assert!(
                matches!(page, Page::Processes { signal: Some(signal), .. } if signal == expected)
            );
        }
        process.suspended = true;
        let mut focus = Some(3 + offset);
        page.refresh(&[process.clone()], None, &mut focus, &text);
        assert_eq!(page.rows(&text)[3 + offset].cells[0], "Resume");
        page.activate(3 + offset);
        assert!(matches!(
            page,
            Page::Processes {
                signal: Some(RunSignal::Resume),
                ..
            }
        ));
        if shell {
            page.activate(1);
            assert!(page.take_shell_attach());
            page.activate(1);
        }
        process.exit = Some(RunExit::Code(0));
        page.refresh(&[process], None, &mut focus, &text);
        assert_eq!(focus, None);
        assert_eq!(page.rows(&text).len(), 1);
        if shell {
            assert!(page.rows(&text)[0].cells[2].ends_with("Last command: echo 中文; true "));
        }
        assert!(!page.take_shell_attach());
    }
}

#[test]
fn restored_tasks_offer_attach_and_cancel_without_process_signals() {
    let text = Text {
        task_attach: "Continue".into(),
        task_cancel: "Cancel".into(),
        task_waiting_confirmation: "Waiting".into(),
        task_cancelled: "Cancelled".into(),
        ..Text::default()
    };
    let mut process = waiting_task();
    let mut page = Page::processes("/submitted".into(), vec![process.clone()], None);
    assert_eq!(page.activate(1), Some(1));
    let rows = page.rows(&text);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].cells[1], "Waiting");
    assert_eq!(rows[1].cells[0], "Continue");
    assert_eq!(rows[2].cells[0], "Cancel");
    page.activate(1);
    assert!(!page.take_shell_attach());
    assert_eq!(page.take_task_attach(), Some("saved-task".into()));
    assert_eq!(page.take_task_attach(), None);
    page.activate(2);
    assert!(matches!(
        page,
        Page::Processes {
            signal: Some(RunSignal::Terminate),
            ..
        }
    ));
    process.task_snapshot.as_mut().unwrap().state = TaskState::Cancelled;
    process.exit = Some(RunExit::Unknown);
    let mut focus = Some(2);
    page.refresh(&[process], None, &mut focus, &text);
    assert_eq!(focus, None);
    assert_eq!(page.rows(&text).len(), 1);
    assert_eq!(page.rows(&text)[0].cells[1], "Cancelled");
}

#[test]
fn disconnected_tasks_show_last_state_and_cannot_be_controlled() {
    let text = Text {
        task_waiting_confirmation: "Waiting".into(),
        task_offline: "Unavailable".into(),
        ..Text::default()
    };
    let mut process = waiting_task();
    process.task_connected = false;
    let mut page = Page::processes("/submitted".into(), vec![process], None);
    assert_eq!(page.activate(1), None);
    let rows = page.rows(&text);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cells[1], "Unavailable · Waiting");
}
