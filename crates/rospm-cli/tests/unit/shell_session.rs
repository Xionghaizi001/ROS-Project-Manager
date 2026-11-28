use super::*;

fn output() -> Output {
    Output::new(&libc::winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: 0,
        ws_ypixel: 0,
    })
}

fn render(output: &mut Output, display: &mut vt100::Parser) {
    let mut bytes = Vec::new();
    output.render(&mut bytes).unwrap();
    display.process(&bytes);
    assert_eq!(
        display.screen().contents(),
        output.parser.screen().contents()
    );
    assert_eq!(
        display.screen().cursor_position(),
        output.parser.screen().cursor_position()
    );
}

#[test]
fn shell_repaint_preserves_the_callers_screen_and_restores_detached_output() {
    let mut output = output();
    let mut display = vt100::Parser::new(24, 80, 100);
    display.process(b"caller history\r\n$ rospm tui");
    let caller = display.screen().contents();
    let cursor = display.screen().cursor_position();
    display.process(b"\x1b[?1049h");
    let prompt = "\x1b[32m(rospm:项目) $ \x1b[0m";
    // Split UTF-8 and escape sequences just as a PTY reader may do.
    for chunk in prompt.as_bytes().chunks(2) {
        output.process(chunk);
    }
    render(&mut output, &mut display);

    // A nested full-screen program must not switch the outer terminal back to the caller.
    output.process(b"\x1b[?1049h\x1b[2J\x1b[Heditor\x1b[?25l");
    render(&mut output, &mut display);
    assert!(display.screen().alternate_screen());
    assert_eq!(display.screen().contents(), "editor");
    output.process(b"\x1b[?1049l\x1b[?25h");
    render(&mut output, &mut display);
    assert!(display.screen().alternate_screen());
    assert!(display.screen().contents().contains("(rospm:项目) $"));

    display.process(b"\x1b[2J\x1b[Hdashboard");
    output.process(b"echo ready\r\nready\r\n$ ");
    output.rendered = None;
    render(&mut output, &mut display);
    assert!(!display.screen().contents().contains("dashboard"));
    assert!(display.screen().contents().contains("ready"));

    // Reattaching an idle shell must restore its prompt even without fresh PTY bytes.
    display.process(b"\x1b[2J\x1b[Htask output");
    output.rendered = None;
    render(&mut output, &mut display);
    display.process(b"\x1b[?1049l");
    assert_eq!(display.screen().contents(), caller);
    assert_eq!(display.screen().cursor_position(), cursor);
}

#[test]
fn shell_resize_and_queries_use_the_virtual_terminal() {
    let mut output = output();
    assert_eq!(output.process(b"ab\x1b[6ncd"), b"\x1b[1;3R");
    output.process(b"\x1b[");
    assert_eq!(output.process(b"?6n"), b"\x1b[?1;5R");
    let size = libc::winsize {
        ws_row: 12,
        ws_col: 40,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let mut display = vt100::Parser::new(24, 80, 0);
    render(&mut output, &mut display);
    assert!(output.resize(&size));
    assert!(output.rendered.is_none());
    display.set_size(12, 40);
    render(&mut output, &mut display);
    assert!(!output.resize(&size));
    assert_eq!(output.process(b"\x1b[18t"), b"\x1b[8;12;40t");
    assert_eq!(
        output.process(b"\x1b[5n\x1b[c\x1b[>c"),
        b"\x1b[0n\x1b[?1;2c\x1b[>0;0;0c"
    );
}

#[test]
fn shell_line_drawing_survives_repaint_and_ascii_restore() {
    let mut output = output();
    output.process(b"\x1b(0lqqk\x1b(B\r\n");
    assert_eq!(output.parser.screen().contents(), "┌──┐");
    let mut display = vt100::Parser::new(24, 80, 0);
    render(&mut output, &mut display);
    assert_eq!(display.screen().contents(), "┌──┐");

    output.process(b"lqqk");
    render(&mut output, &mut display);
    assert_eq!(display.screen().contents(), "┌──┐\nlqqk");

    display.process(b"\x1b[2J\x1b[Hdashboard");
    output.rendered = None;
    render(&mut output, &mut display);
    assert_eq!(display.screen().contents(), "┌──┐\nlqqk");
}

#[test]
fn shell_charsets_preserve_control_sequences_and_split_utf8() {
    let bytes = "\x1b)0\x0e\x1b[32mlqqk\x1b[6n\x1b]2;lqqk\x1b\\中文\x0flqqk\x1b[0m".as_bytes();
    for size in [1, 2, 7, bytes.len()] {
        let mut output = output();
        let replies: Vec<_> = bytes.chunks(size).flat_map(|b| output.process(b)).collect();
        assert_eq!(output.parser.screen().contents(), "┌──┐中文lqqk");
        assert_eq!(replies, b"\x1b[1;5R");
        assert_eq!(output.parser.screen().title(), "lqqk");
        assert_eq!(
            output.parser.screen().cell(0, 0).unwrap().fgcolor(),
            vt100::Color::Idx(2)
        );
    }
}

#[test]
fn shell_charset_designation_and_reset() {
    for (bytes, expected) in [
        (&b"\x1b(0lqk\x1b(Blqk"[..], "┌─┐lqk"),
        (&b"\x1b)0\x0emqj\x0fmqj"[..], "└─┘mqj"),
        (&b"\x1b)0\x0ex\x1b)Bx"[..], "│x"),
        (&b"\x1b(0\x1b)0\x0e\x1bclqk\x0elqk"[..], "lqklqk"),
        (&b"\x1b(0\x1b7\x1bc\x1b8lqk"[..], "lqk"),
    ] {
        let mut output = output();
        output.process(bytes);
        assert_eq!(output.parser.screen().contents(), expected);
    }
}

#[test]
fn shell_restores_charsets_with_the_saved_cursor() {
    for (bytes, expected) in [
        (&b"\x1b)0\x0e\x1b7\x0f\x1b)B\x1b8q"[..], "─"),
        (&b"a\x1b[?25;1049h\x1b(0q\x1b[?1049lq"[..], "aq"),
        (&b"\x1b(0\x1b[?1049h\x1b(Bq\x1b[?1049llqk"[..], "┌─┐"),
    ] {
        let mut output = output();
        output.process(bytes);
        assert_eq!(output.parser.screen().contents(), expected);
    }
}

fn capture(input: &str, prompt: &str) -> (Option<String>, std::process::Output) {
    let (command, path) = anonymous_rc("").unwrap();
    let script = format!(
        "HISTCONTROL=ignorespace\nHISTIGNORE='*private*'\nHISTSIZE=100\nHISTTIMEFORMAT='%F '\nshopt -s lithist\nhistory -s 'old command'\nrospm() {{ :; }}\nPS0='before-command\\n'\n{prompt}\n{}",
        command_tracking_rc(&path)
    );
    let (_rc, path) = anonymous_rc(&script).unwrap();
    let mut child = Command::new("bash")
        .args(["--noprofile", "--rcfile"])
        .arg(path)
        .arg("-i")
        .env("HISTFILE", "/dev/null")
        .env_remove("PROMPT_COMMAND")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{:?}", output);
    (read_command(&command).unwrap(), output)
}

#[test]
fn captures_full_commands_before_execution_and_preserves_prompt_hooks() {
    for prompt in [
        "PROMPT_COMMAND='printf \"status:%s\\n\" \"$?\"'",
        "PROMPT_COMMAND=('printf \"status:%s\\n\" \"$?\"' 'printf \"prompt-hook\\n\"')",
    ] {
        let (command, output) = capture("false\nrospm background\nrospm exit\nexit\n", prompt);
        assert_eq!(command.as_deref(), Some("false"));
        assert!(String::from_utf8_lossy(&output.stdout).contains("status:1"));
        assert!(String::from_utf8_lossy(&output.stderr).contains("before-command"));
    }
    for command in [
        "printf '%s\\n' 中文; true",
        "printf '%s\\n' 'first\nsecond'",
        "exec /bin/true",
        ": &",
    ] {
        let (captured, _) = capture(&format!("{command}\nrospm background\nexit\n"), "");
        assert_eq!(captured.as_deref(), Some(command));
    }
}

#[test]
fn skips_old_ignored_and_control_commands_and_bounds_capture() {
    for input in [
        "rospm background\nexit\n",
        " echo hidden\nexit\n",
        "echo private\nexit\n",
    ] {
        assert_eq!(capture(input, "").0, None);
    }
    assert_eq!(
        capture(
            "echo visible\n echo hidden\necho private\nrospm background ;\nexit\n",
            ""
        )
        .0
        .as_deref(),
        Some("echo visible")
    );
    assert_eq!(
        capture("set +o history\necho hidden\nexit\n", "")
            .0
            .as_deref(),
        Some("set +o history")
    );
    let command = format!(": #{}", "x".repeat(5000));
    assert_eq!(
        capture(&format!("{command}\nexit\n"), "").0.as_deref(),
        Some(&command[..4096])
    );
}

#[test]
fn ignores_incomplete_command_updates() {
    let (file, _) = anonymous_rc("").unwrap();
    assert_eq!(read_command(&file).unwrap(), None);
    file.write_all_at(b"echo complete", 0).unwrap();
    assert_eq!(read_command(&file).unwrap(), None);
    file.write_all_at(b"\0", 13).unwrap();
    assert_eq!(
        read_command(&file).unwrap().as_deref(),
        Some("echo complete")
    );
}
