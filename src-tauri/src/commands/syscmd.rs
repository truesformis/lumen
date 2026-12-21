//! Native Windows command execution command.

use crate::syscmd::{self, CommandArgs, CommandOutcome};

#[tauri::command]
pub fn system_command_execute(
    id: String,
    args: Option<CommandArgs>,
    confirmed: bool,
    lang: Option<String>,
) -> Result<CommandOutcome, String> {
    let args = args.unwrap_or_default();
    let language = lang.unwrap_or_else(|| "en".into());
    syscmd::execute(&id, &args, confirmed, &language)
}
