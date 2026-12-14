use anyhow::{bail, Result};
use rospm_core::editor::{self, Target};
use serde_json::json;

use super::{locate, Global};
use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum EditorKind {
    Vscode,
    Clion,
    #[value(alias = "buildcontainer")]
    Devcontainer,
}

pub fn editor(global: &Global, kind: Option<EditorKind>) -> Result<()> {
    let target = match kind {
        Some(EditorKind::Vscode) => Some(Target::Vscode),
        Some(EditorKind::Clion) => Some(Target::Clion),
        Some(EditorKind::Devcontainer) => bail!("{}", tr("cli.editor.docker_pending")),
        None => None,
    };
    let report = editor::generate(&locate(global)?, target)?;

    if global.json {
        println!(
            "{}",
            json!({
                "ok": true,
                "written": report.written,
                "preserved": report.preserved,
                "database": report.database,
                "compile_commands": report.compile_commands,
                "source_commands": report.source_commands,
                "warnings": report.warnings.iter().map(ToString::to_string).collect::<Vec<_>>(),
            })
        );
    } else {
        for message in report.messages() {
            println!("{message}");
        }
        for warning in report.warnings {
            eprintln!("{warning}");
        }
    }
    Ok(())
}
