//! Small observable steps. This is a workflow guard, not a general shell sandbox.
use crate::homai_actions::ProposedAction;
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ActionExplanation {
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub risk: String,
}
pub fn explanation(
    value: &serde_json::Value,
    fallback: Option<&str>,
) -> Result<ActionExplanation, String> {
    let args = value
        .pointer("/function/arguments")
        .and_then(|v| v.as_str())
        .ok_or("Tool arguments missing")?;
    let mut info: ActionExplanation =
        serde_json::from_str(args).map_err(|_| "Invalid action explanation")?;
    if info.reason.trim().is_empty() {
        info.reason = fallback.unwrap_or("").trim().chars().take(800).collect();
    }
    if info.reason.trim().is_empty() || info.reason.len() > 1600 || info.risk.len() > 1600 {
        return Err(
            "Explain briefly why this step is needed in reason before requesting execution".into(),
        );
    }
    Ok(info)
}
pub fn validate_step(action: &ProposedAction) -> Result<(), String> {
    let ProposedAction::Command { command } = action else {
        return Ok(());
    };
    if command.len() > 2048 {
        return Err(
            "Split the task into short observable commands; do not generate a long script".into(),
        );
    }
    let mut quote = None;
    let mut escaped = false;
    let chars: Vec<char> = command.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' && quote != Some('\'') {
            escaped = true;
            continue;
        }
        if quote == Some(c) {
            quote = None;
            continue;
        }
        if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
            continue;
        }
        if quote != Some('\'') && (c == '`' || (c == '$' && chars.get(i + 1) == Some(&'('))) {
            return Err("Use separate observable steps instead of command substitution".into());
        }
        if quote.is_none()
            && (matches!(c, ';' | '\n' | '\r')
                || (c == '&' && (i == 0 || chars[i - 1] != '>'))
                || (c == '|' && chars.get(i + 1) == Some(&'|'))
                || (c == '<' && chars.get(i + 1) == Some(&'<')))
        {
            return Err("Use one command or a short pipeline per step; wait for its result before continuing".into());
        }
    }
    // Block interactive credential prompts in captured model commands. A dedicated
    // human-only handoff is used for authentication and password changes instead.
    let parsed = shell_words::split(command).map_err(|_| "Unclosed quotes in command")?;
    let words: Vec<&str> = parsed.iter().map(String::as_str).collect();
    for (index, word) in words.iter().enumerate() {
        let executable = word.rsplit('/').next().unwrap_or(word);
        if executable == "sudo" {
            let options: Vec<_> = words[index + 1..]
                .iter()
                .take_while(|w| w.starts_with('-'))
                .copied()
                .collect();
            if !options
                .iter()
                .any(|option| *option == "-n" || *option == "--non-interactive")
                || options
                    .iter()
                    .any(|o| o.contains('S') || *o == "--stdin" || *o == "-A" || *o == "--askpass")
            {
                return Err("Captured commands require sudo -n. Use terminal_input for sudo authentication; never send passwords in commands".into());
            }
        }
        if matches!(
            executable,
            "passwd" | "su" | "nano" | "vim" | "vi" | "sudoedit"
        ) {
            return Err("Use terminal_input for password entry, or write_file for noninteractive edits; do not open an interactive program in a captured step".into());
        }
        if matches!(executable, "eval" | "base64")
            || executable.ends_with(".sh")
            || (matches!(
                executable,
                "sh" | "bash" | "python" | "python3" | "perl" | "node"
            ) && words
                .get(index + 1)
                .is_some_and(|w| matches!(*w, "-c" | "-e")))
        {
            return Err("Do not hide multi-step work in an interpreter or encoded script".into());
        }
    }
    Ok(())
}
/// Conservative confirmation for recognizable access/authentication changes;
/// arbitrary shell commands cannot be completely classified by string matching.
pub fn access_risk(action: &ProposedAction) -> Option<&'static str> {
    if matches!(action, ProposedAction::TerminalInput { purpose } if purpose == "root_password") {
        return Some("Changing the root password changes administrative access. Only the human may enter the new password in the terminal.");
    }
    let text = match action {
        ProposedAction::Command { command } => command.to_lowercase(),
        ProposedAction::FileEdit { path, content } => format!("{path}\n{content}").to_lowercase(),
        _ => return None,
    };
    let words = shell_words::split(&text).unwrap_or_default();
    if words.iter().any(|word| {
        matches!(
            word.rsplit('/').next().unwrap_or(word),
            "rm" | "rmdir"
                | "shred"
                | "wipefs"
                | "mkfs"
                | "mkfs.ext4"
                | "mkfs.xfs"
                | "dd"
                | "truncate"
        )
    }) || words.windows(2).any(|pair| {
        matches!(
            (pair[0].as_str(), pair[1].as_str()),
            ("terraform", "destroy")
                | ("kubectl", "delete")
                | ("apt", "purge")
                | ("apt-get", "purge")
                | ("apt", "remove")
                | ("apt-get", "remove")
        )
    }) || (text.contains("docker")
        && words
            .iter()
            .any(|word| matches!(word.as_str(), "prune" | "rm")))
    {
        return Some("This step can permanently delete data, infrastructure or required system components. Review its exact scope and recovery plan before continuing.");
    }
    let writes = words
        .iter()
        .any(|word| matches!(word.as_str(), "enable" | "disable" | "stop"))
        || matches!(action, ProposedAction::FileEdit { .. })
        || [
            "sed -i",
            "tee ",
            "chmod ",
            "chown ",
            "cp ",
            "mv ",
            "rm ",
            "install ",
            " >",
            " enable ",
            " disable ",
            " restart ",
            " reload ",
        ]
        .iter()
        .any(|needle| text.contains(needle));
    if writes
        && [
            "sshd_config",
            "sudoers",
            "authorized_keys",
            "/etc/pam",
            "/etc/shadow",
            "/etc/passwd",
            "ufw",
            "iptables",
            " ssh",
            " sshd",
        ]
        .iter()
        .any(|needle| text.contains(needle))
    {
        Some("This step changes authentication, administrative access or SSH availability. It can expose the host or lock out connections. Review the exact change and recovery plan before continuing.")
    } else {
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn command(text: &str) -> ProposedAction {
        ProposedAction::Command {
            command: text.into(),
        }
    }
    #[test]
    fn short_steps_reject_batches_and_interactive_sudo() {
        for cmd in [
            "sudo sshd -t",
            "id; uname -s",
            "id && whoami",
            "sh -c 'uname; id'",
            "sudo -S id",
            "sudo -n passwd root",
            "echo $(id)",
        ] {
            assert!(validate_step(&command(cmd)).is_err(), "{cmd}");
        }
        for cmd in [
            "sudo -n /usr/sbin/sshd -t",
            "sudo -n /usr/sbin/sshd -T | grep permitrootlogin",
            "printf '%s' 'one; two'",
            "cat /etc/os-release",
        ] {
            assert!(validate_step(&command(cmd)).is_ok(), "{cmd}");
        }
    }
    #[test]
    fn security_changes_require_confirmation_but_reads_do_not() {
        assert!(
            access_risk(&command("sudo -n tee /etc/ssh/sshd_config.d/00-local.conf")).is_some()
        );
        assert!(access_risk(&command(
            "sudo -n cat /etc/ssh/sshd_config.d/50-cloud-init.conf"
        ))
        .is_none());
        assert!(access_risk(&command("sudo -n sed -n '1,140p' /etc/ssh/sshd_config")).is_none());
        assert!(access_risk(&command("sudo -n sshd -t")).is_none());
        assert!(access_risk(&command("sudo -n sed -i 's/a/b/' /etc/ssh/sshd_config")).is_some());
    }
}

/// Observed validation gates known SSH service operations. Not a shell sandbox.
#[derive(Default)]
pub struct AccessWorkflow {
    ssh_validated: bool,
}
impl AccessWorkflow {
    pub fn before(&mut self, action: &ProposedAction) -> Result<(), String> {
        if let ProposedAction::Command { command } = action {
            let words = shell_words::split(command).unwrap_or_default();
            let service = words.iter().any(|word| {
                matches!(
                    word.as_str(),
                    "ssh" | "sshd" | "ssh.service" | "sshd.service" | "ssh.socket"
                )
            });
            let apply = words.iter().any(|word| {
                matches!(
                    word.as_str(),
                    "restart" | "reload" | "try-restart" | "reload-or-restart"
                )
            });
            if service && apply && !self.ssh_validated {
                return Err("Run a standalone sshd -t against the active configuration and observe exit code 0 before reloading or restarting SSH. Keep the existing connection open.".into());
            }
        }
        let text = match action {
            ProposedAction::Command { command } => command.as_str(),
            ProposedAction::FileEdit { path, .. } => path.as_str(),
            _ => "",
        };
        if text.contains("sshd_config") && access_risk(action).is_some() {
            self.ssh_validated = false;
        }
        Ok(())
    }
    pub fn observe(&mut self, action: &ProposedAction, exit_code: Option<i32>) {
        let ProposedAction::Command { command } = action else {
            return;
        };
        let words = shell_words::split(command).unwrap_or_default();
        let args: Vec<_> = words.iter().map(String::as_str).collect();
        let executable = |value: &str| value.rsplit('/').next() == Some("sshd");
        let validation = match args.as_slice() {
            [program, "-t"] => executable(program),
            ["sudo", "-n", program, "-t"] => executable(program),
            _ => false,
        };
        if validation {
            self.ssh_validated = exit_code == Some(0);
        }
    }
}
#[cfg(test)]
mod access_workflow_tests {
    use super::*;
    fn cmd(text: &str) -> ProposedAction {
        ProposedAction::Command {
            command: text.into(),
        }
    }
    #[test]
    fn ssh_restart_requires_successful_current_validation() {
        let mut flow = AccessWorkflow::default();
        let apply = cmd("sudo -n systemctl reload ssh");
        let validate = cmd("sudo -n /usr/sbin/sshd -t");
        assert!(flow.before(&apply).is_err());
        flow.observe(&validate, Some(1));
        assert!(flow.before(&apply).is_err());
        flow.observe(&validate, Some(0));
        assert!(flow.before(&apply).is_ok());
        flow.before(&ProposedAction::FileEdit {
            path: "/etc/ssh/sshd_config".into(),
            content: "PermitRootLogin yes".into(),
        })
        .unwrap();
        assert!(flow.before(&apply).is_err());
    }
}
