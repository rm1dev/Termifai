//! Session-bound action approval state, independent of transport and UI.
use crate::model::homai::PermissionMode;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProposedAction {
    Command {
        command: String,
    },
    FileEdit {
        path: String,
        content: String,
    },
    TerminalInteraction {
        input: String,
    },
    TerminalInput {
        purpose: String,
        command: Option<String>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAction {
    pub id: String,
    pub conversation_id: String,
    /// A new connection must have a new session ID.
    pub session_id: String,
    pub action: ProposedAction,
}

#[derive(Default)]
pub struct ApprovalQueue {
    pending: HashMap<String, PendingAction>,
    issued: HashSet<String>,
    approved: HashSet<String>,
}

impl ApprovalQueue {
    pub fn propose(
        &mut self,
        proposal: PendingAction,
        mode: PermissionMode,
    ) -> Result<bool, String> {
        if !mode.allows_actions() {
            return Err("Terminal actions are disabled in Chat only mode".into());
        }
        if proposal.id.is_empty()
            || proposal.session_id.is_empty()
            || proposal.conversation_id.is_empty()
        {
            return Err("Action requires an ID, conversation and live session".into());
        }
        if self.issued.contains(&proposal.id) {
            return Err("Action ID already used".into());
        }
        let ask = mode.requires_approval()
            || crate::homai_execution_policy::access_risk(&proposal.action).is_some();
        if !ask {
            self.approved.insert(proposal.id.clone());
        }
        self.issued.insert(proposal.id.clone());
        self.pending.insert(proposal.id.clone(), proposal);
        Ok(ask)
    }

    /// Called only after an explicit approval from the owning conversation.
    pub fn approve(
        &mut self,
        id: &str,
        conversation_id: &str,
        session_id: &str,
    ) -> Result<(), String> {
        let proposal = self.pending.get(id).ok_or("Action no longer pending")?;
        if proposal.conversation_id != conversation_id || proposal.session_id != session_id {
            return Err("Approval does not belong to this conversation and session".into());
        }
        self.approved.insert(id.to_string());
        Ok(())
    }

    /// Consume the exact stored proposal. The caller cannot replace its args.
    /// `live_session_id` must come from the execution target, not active UI tab.
    pub fn take(
        &mut self,
        id: &str,
        conversation_id: &str,
        live_session_id: &str,
    ) -> Result<PendingAction, String> {
        let proposal = self.pending.get(id).ok_or("Action no longer pending")?;
        if proposal.conversation_id != conversation_id || proposal.session_id != live_session_id {
            return Err("Action does not belong to this conversation and session".into());
        }
        if !self.approved.remove(id) {
            return Err("Action requires approval".into());
        }
        self.pending
            .remove(id)
            .ok_or_else(|| "Action no longer pending".into())
    }

    pub fn reject(&mut self, id: &str, conversation_id: &str) -> Result<(), String> {
        let proposal = self.pending.get(id).ok_or("Action no longer pending")?;
        if proposal.conversation_id != conversation_id {
            return Err("Action belongs to another conversation".into());
        }
        self.pending.remove(id);
        self.approved.remove(id);
        Ok(())
    }

    pub fn invalidate_session(&mut self, session_id: &str) {
        self.pending
            .retain(|_, action| action.session_id != session_id);
        self.approved.retain(|id| self.pending.contains_key(id));
    }

    pub fn cancel_conversation(&mut self, conversation_id: &str) {
        self.pending
            .retain(|_, action| action.conversation_id != conversation_id);
        self.approved.retain(|id| self.pending.contains_key(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn proposal() -> PendingAction {
        PendingAction {
            id: "a".into(),
            conversation_id: "chat".into(),
            session_id: "ssh-1".into(),
            action: ProposedAction::Command {
                command: "uname -a".into(),
            },
        }
    }
    #[test]
    fn approval_is_bound_to_original_session_and_consumed_once() {
        let mut queue = ApprovalQueue::default();
        assert!(queue
            .propose(proposal(), PermissionMode::Supervised)
            .unwrap());
        assert!(queue.take("a", "chat", "local-1").is_err());
        assert!(queue.take("a", "another-chat", "ssh-1").is_err());
        assert!(queue.take("a", "chat", "ssh-1").is_err());
        queue.approve("a", "chat", "ssh-1").unwrap();
        assert_eq!(queue.take("a", "chat", "ssh-1").unwrap(), proposal());
        assert!(queue.take("a", "chat", "ssh-1").is_err());
    }
    #[test]
    fn disconnect_and_cancellation_invalidate_proposals() {
        let mut queue = ApprovalQueue::default();
        queue
            .propose(proposal(), PermissionMode::FullAccess)
            .unwrap();
        queue.invalidate_session("ssh-1");
        assert!(queue.take("a", "chat", "ssh-1").is_err());
        let mut queue = ApprovalQueue::default();
        queue
            .propose(proposal(), PermissionMode::Supervised)
            .unwrap();
        queue.cancel_conversation("chat");
        assert!(queue.take("a", "chat", "ssh-1").is_err());
    }
    #[test]
    fn all_actions_follow_the_selected_permission_mode() {
        for action in [
            ProposedAction::Command {
                command: "echo value > config".into(),
            },
            ProposedAction::FileEdit {
                path: "config".into(),
                content: "value".into(),
            },
            ProposedAction::TerminalInteraction { input: "y".into() },
        ] {
            let mut pending = proposal();
            pending.action = action;
            let mut chat = ApprovalQueue::default();
            assert!(chat
                .propose(pending.clone(), PermissionMode::ChatOnly)
                .is_err());
            assert!(chat.approve("a", "chat", "ssh-1").is_err());
            assert!(chat.take("a", "chat", "ssh-1").is_err());
            let mut supervised = ApprovalQueue::default();
            assert!(supervised
                .propose(pending.clone(), PermissionMode::Supervised)
                .unwrap());
            assert!(supervised.take("a", "chat", "ssh-1").is_err());
            supervised.approve("a", "chat", "ssh-1").unwrap();
            assert_eq!(supervised.take("a", "chat", "ssh-1").unwrap(), pending);
            let mut full = ApprovalQueue::default();
            assert!(!full
                .propose(pending.clone(), PermissionMode::FullAccess)
                .unwrap());
            assert_eq!(full.take("a", "chat", "ssh-1").unwrap(), pending);
        }
    }

    #[test]
    fn full_access_still_requires_confirmation_for_access_changes() {
        for action in [
            ProposedAction::FileEdit {
                path: "/etc/ssh/sshd_config.d/00-local.conf".into(),
                content: "PermitRootLogin yes\n".into(),
            },
            ProposedAction::TerminalInput {
                purpose: "root_password".into(),
                command: None,
            },
            ProposedAction::TerminalInput {
                purpose: "command_authentication".into(),
                command: Some("ssh-copy-id user@host".into()),
            },
        ] {
            let mut item = proposal();
            item.action = action;
            let mut queue = ApprovalQueue::default();
            assert!(queue.propose(item, PermissionMode::FullAccess).unwrap());
            assert!(queue.take("a", "chat", "ssh-1").is_err());
            queue.approve("a", "chat", "ssh-1").unwrap();
            assert!(queue.take("a", "chat", "ssh-1").is_ok());
        }
    }

    #[test]
    fn pending_arguments_cannot_be_overwritten() {
        let mut queue = ApprovalQueue::default();
        queue
            .propose(proposal(), PermissionMode::Supervised)
            .unwrap();
        let mut changed = proposal();
        changed.action = ProposedAction::Command {
            command: "rm important-file".into(),
        };
        assert!(queue.propose(changed, PermissionMode::FullAccess).is_err());
        assert!(queue.take("a", "chat", "ssh-1").is_err());
        queue.approve("a", "chat", "ssh-1").unwrap();
        assert_eq!(queue.take("a", "chat", "ssh-1").unwrap(), proposal());
    }
}
