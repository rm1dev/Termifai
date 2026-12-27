//! Passive context supplied by Termifai. Building it never executes a command.
use crate::model::hosts::{Host, OsKind};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionProfile {
    pub name: String,
    pub address: String,
    pub port: u16,
    pub login_user: String,
    pub configured_os: Option<&'static str>,
    pub configured_directory: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalLaunch {
    pub application_platform: &'static str,
    pub application_architecture: &'static str,
    pub initial_directory: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentState {
    pub source: &'static str,
    pub session_id: Option<String>,
    pub host_id: Option<String>,
    pub transport: &'static str,
    pub process_alive: bool,
    pub shell: Option<&'static str>,
    pub connection_profile: Option<ConnectionProfile>,
    pub local_launch: Option<LocalLaunch>,
    pub current_user: Option<String>,
    pub current_uid: Option<u32>,
    pub current_directory: Option<String>,
    pub effective_privilege: &'static str,
    pub sudo_status: &'static str,
    pub scope: &'static str,
}
impl EnvironmentState {
    pub fn supplied(
        session_id: Option<String>,
        host_id: Option<String>,
        shell: Option<&'static str>,
        initial_directory: Option<String>,
        host: Option<&Host>,
    ) -> Self {
        let remote = host_id.is_some();
        let connection_profile =
            host.filter(|host| Some(&host.id) == host_id.as_ref())
                .map(|host| ConnectionProfile {
                    name: host.name.clone(),
                    address: host.hostname.clone(),
                    port: host.port,
                    login_user: host.user.clone(),
                    configured_os: match host.os {
                        OsKind::Ubuntu => Some("Ubuntu"),
                        OsKind::Debian => Some("Debian"),
                        OsKind::Centos => Some("CentOS"),
                        OsKind::Alpine => Some("Alpine"),
                        OsKind::Macos => Some("macOS"),
                        OsKind::Windows => Some("Windows"),
                        OsKind::Other => None,
                    },
                    configured_directory: host.working_directory.clone(),
                });
        let attached = session_id.is_some();
        Self { source:"Termifai session metadata",session_id,host_id,transport:if !attached {"detached"}else if remote {"ssh"}else{"local-pty"},process_alive:attached,shell,connection_profile,
            local_launch: (attached && !remote).then_some(LocalLaunch {application_platform:std::env::consts::OS,application_architecture:std::env::consts::ARCH,initial_directory}),
            current_user:None,current_uid:None,current_directory:None,effective_privilege:"unknown",sudo_status:"unknown",
            scope:"Connection-profile and launch facts supplied by Termifai, not a live shell scan. Configured OS/login/directory are not proof of current effective user, cwd, sudo authorization or OS version. Manual SSH, container or su changes may alter execution context. No discovery command was run. Use supplied facts; inspect only missing facts necessary for the user's task, not merely to populate this metadata." }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn host() -> Host {
        serde_json::from_value(serde_json::json!({"id":"remote","name":"test","hostname":"host.example","port":22,"user":"root","os":"ubuntu","password":"NEVER_INCLUDE_PASSWORD","sshKeyId":"NEVER_INCLUDE_KEY"})).unwrap()
    }
    #[test]
    fn profile_context_is_passive_redacted_and_does_not_grant_privilege() {
        let host = host();
        let state = EnvironmentState::supplied(
            Some("session".into()),
            Some("remote".into()),
            Some("POSIX"),
            Some("LOCAL_HOME_MUST_NOT_LEAK".into()),
            Some(&host),
        );
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains("Ubuntu"));
        assert!(json.contains("host.example"));
        assert!(!json.contains("NEVER_INCLUDE"));
        assert!(!json.contains("LOCAL_HOME_MUST_NOT_LEAK"));
        assert_eq!(state.effective_privilege, "unknown");
        assert!(state.current_uid.is_none());
        assert!(state.current_user.is_none());
        assert!(state.local_launch.is_none());
        assert_eq!(state.connection_profile.unwrap().login_user, "root");
    }
    #[test]
    fn missing_remote_profile_never_falls_back_to_local_machine() {
        let state = EnvironmentState::supplied(
            Some("s".into()),
            Some("deleted-host".into()),
            None,
            Some("local".into()),
            None,
        );
        assert_eq!(state.transport, "ssh");
        assert!(state.local_launch.is_none());
        assert!(state.connection_profile.is_none());
        let local = EnvironmentState::supplied(
            Some("l".into()),
            None,
            None,
            Some("start-directory".into()),
            None,
        );
        assert!(local.local_launch.is_some());
        assert!(local.current_directory.is_none());
        assert_eq!(local.sudo_status, "unknown");
    }
}
