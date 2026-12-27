use crate::bastion::{SyncHostsOutput, SyncedGroup};
use crate::model::bastion::{
    BastionProviderKind, GroupBastionMeta, HostBastionMeta, HostSyncState,
};
use crate::model::hosts::{Host, HostGroup, HostsVault};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub const PROVIDER_ROOT_EXTERNAL_ID: &str = "__provider_root__";

#[derive(Clone, Debug)]
pub struct SyncReconcileOptions {
    pub remove_missing: bool,
    pub now_iso: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDiffSummary {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub unchanged: usize,
    pub groups_added: usize,
    pub groups_updated: usize,
    pub groups_removed: usize,
    pub removed_host_ids: Vec<String>,
    pub removed_group_ids: Vec<String>,
}

fn deterministic_id(prefix: &str, parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for (idx, part) in parts.iter().enumerate() {
        if idx > 0 {
            hasher.update([0u8]);
        }
        hasher.update(part.as_bytes());
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        hex.push_str(&format!("{:02x}", b));
    }
    format!("{prefix}-{hex}")
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct HostSyncKey {
    external_asset_id: String,
    account_name: String,
}

impl HostSyncKey {
    fn new(external_asset_id: &str, account_name: Option<&str>) -> Self {
        Self {
            external_asset_id: external_asset_id.to_string(),
            account_name: account_name.unwrap_or("").trim().to_string(),
        }
    }
}

fn merge_tags(
    existing_tags: &[String],
    prev_synced: &[String],
    next_synced: &[String],
) -> Vec<String> {
    let prev_set: HashSet<&str> = prev_synced.iter().map(String::as_str).collect();
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for t in next_synced {
        let trimmed = t.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    for t in existing_tags {
        let trimmed = t.trim();
        if !trimmed.is_empty() && !prev_set.contains(trimmed) && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn normalize_synced_tags(tags: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for t in tags {
        let trimmed = t.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

struct ProviderSyncTarget<'a> {
    id: &'a str,
    kind: BastionProviderKind,
    name: &'a str,
}

fn reconcile_groups(
    vault: &mut HostsVault,
    provider: ProviderSyncTarget<'_>,
    incoming_groups: &[SyncedGroup],
    has_any_content: bool,
    now_iso: &str,
    summary: &mut SyncDiffSummary,
) -> HashMap<String, String> {
    let mut existing_by_ext: HashMap<String, HostGroup> = HashMap::new();
    for g in &vault.groups {
        if let Some(ref b) = g.bastion {
            if b.provider_id == provider.id {
                existing_by_ext.insert(b.external_node_id.clone(), g.clone());
            }
        }
    }

    let mut ext_to_group_id: HashMap<String, String> = HashMap::new();

    let need_root = has_any_content || existing_by_ext.contains_key(PROVIDER_ROOT_EXTERNAL_ID);
    let root_id = if need_root {
        let root_id = existing_by_ext
            .get(PROVIDER_ROOT_EXTERNAL_ID)
            .map(|g| g.id.clone())
            .unwrap_or_else(|| deterministic_id("bg", &[provider.id, PROVIDER_ROOT_EXTERNAL_ID]));
        ext_to_group_id.insert(PROVIDER_ROOT_EXTERNAL_ID.to_string(), root_id.clone());

        let desired_meta = GroupBastionMeta {
            provider_kind: provider.kind,
            provider_id: provider.id.to_string(),
            external_node_id: PROVIDER_ROOT_EXTERNAL_ID.to_string(),
            external_node_key: None,
        };
        if let Some(existing) = vault.groups.iter_mut().find(|g| g.id == root_id) {
            let changed = existing.name != provider.name
                || existing.parent_id.is_some()
                || existing.bastion.as_ref() != Some(&desired_meta);
            if changed {
                existing.name = provider.name.to_string();
                existing.parent_id = None;
                existing.bastion = Some(desired_meta);
                existing.updated_at = Some(now_iso.to_string());
                summary.groups_updated += 1;
            }
        } else {
            vault.groups.push(HostGroup {
                id: root_id.clone(),
                name: provider.name.to_string(),
                parent_id: None,
                updated_at: Some(now_iso.to_string()),
                bastion: Some(desired_meta),
            });
            summary.groups_added += 1;
        }
        Some(root_id)
    } else {
        None
    };

    // Pass 1: allocate deterministic or preserved IDs for all incoming groups.
    for g in incoming_groups {
        if g.external_id == PROVIDER_ROOT_EXTERNAL_ID {
            continue;
        }
        let id = existing_by_ext
            .get(&g.external_id)
            .map(|existing| existing.id.clone())
            .unwrap_or_else(|| deterministic_id("bg", &[provider.id, &g.external_id]));
        ext_to_group_id.insert(g.external_id.clone(), id);
    }

    // Pass 2: upsert each incoming group with cycle-safe parent resolution.
    let incoming_map: HashMap<&str, &SyncedGroup> = incoming_groups
        .iter()
        .map(|g| (g.external_id.as_str(), g))
        .collect();

    for g in incoming_groups {
        if g.external_id == PROVIDER_ROOT_EXTERNAL_ID {
            continue;
        }
        let id = ext_to_group_id[&g.external_id].clone();
        let parent_ext = resolve_acyclic_parent(g, &incoming_map);
        let desired_parent_id = parent_ext
            .and_then(|ext| ext_to_group_id.get(ext).cloned())
            .or_else(|| root_id.clone());

        let desired_meta = GroupBastionMeta {
            provider_kind: provider.kind,
            provider_id: provider.id.to_string(),
            external_node_id: g.external_id.clone(),
            external_node_key: g.external_key.clone(),
        };

        if let Some(existing) = vault.groups.iter_mut().find(|item| item.id == id) {
            let changed = existing.name != g.name
                || existing.parent_id != desired_parent_id
                || existing.bastion.as_ref() != Some(&desired_meta);
            if changed {
                existing.name = g.name.clone();
                existing.parent_id = desired_parent_id;
                existing.bastion = Some(desired_meta);
                existing.updated_at = Some(now_iso.to_string());
                summary.groups_updated += 1;
            }
        } else {
            vault.groups.push(HostGroup {
                id,
                name: g.name.clone(),
                parent_id: desired_parent_id,
                updated_at: Some(now_iso.to_string()),
                bastion: Some(desired_meta),
            });
            summary.groups_added += 1;
        }
    }

    ext_to_group_id
}

fn resolve_acyclic_parent<'a>(
    group: &'a SyncedGroup,
    all: &HashMap<&str, &'a SyncedGroup>,
) -> Option<&'a str> {
    let mut visited: HashSet<&str> = HashSet::new();
    visited.insert(group.external_id.as_str());
    let mut cur = group.parent_external_id.as_deref();
    let direct_parent = cur?;

    while let Some(pid) = cur {
        if !visited.insert(pid) {
            return None;
        }
        cur = all.get(pid).and_then(|g| g.parent_external_id.as_deref());
    }
    Some(direct_parent)
}

fn prune_stale_groups(
    vault: &mut HostsVault,
    provider_id: &str,
    valid_incoming_ext_ids: &HashSet<String>,
    summary: &mut SyncDiffSummary,
) {
    loop {
        let referenced_by_host: HashSet<String> = vault
            .hosts
            .iter()
            .filter_map(|h| h.group_id.clone())
            .collect();
        let referenced_by_child_group: HashSet<String> = vault
            .groups
            .iter()
            .filter_map(|g| g.parent_id.clone())
            .collect();

        let mut removed_any = false;
        let mut next_groups = Vec::with_capacity(vault.groups.len());
        for g in vault.groups.drain(..) {
            let should_remove = if let Some(ref meta) = g.bastion {
                meta.provider_id == provider_id
                    && !valid_incoming_ext_ids.contains(&meta.external_node_id)
                    && !referenced_by_host.contains(&g.id)
                    && !referenced_by_child_group.contains(&g.id)
            } else {
                false
            };
            if should_remove {
                summary.groups_removed += 1;
                summary.removed_group_ids.push(g.id);
                removed_any = true;
            } else {
                next_groups.push(g);
            }
        }
        vault.groups = next_groups;
        if !removed_any {
            break;
        }
    }
}

pub fn reconcile_synced_hosts(
    vault: &mut HostsVault,
    provider_id: &str,
    provider_kind: BastionProviderKind,
    provider_name: &str,
    incoming: &SyncHostsOutput,
    opts: &SyncReconcileOptions,
) -> SyncDiffSummary {
    let mut summary = SyncDiffSummary::default();

    let has_any_content = !incoming.groups.is_empty() || !incoming.hosts.is_empty();
    let ext_to_group_id = reconcile_groups(
        vault,
        ProviderSyncTarget {
            id: provider_id,
            kind: provider_kind,
            name: provider_name,
        },
        &incoming.groups,
        has_any_content,
        &opts.now_iso,
        &mut summary,
    );
    let root_group_id = ext_to_group_id.get(PROVIDER_ROOT_EXTERNAL_ID).cloned();

    let existing_group_ids: HashSet<String> = vault.groups.iter().map(|g| g.id.clone()).collect();

    // Index existing synced hosts for this provider by (external_asset_id, account_name).
    let mut existing_indices: HashMap<HostSyncKey, usize> = HashMap::new();
    for (idx, host) in vault.hosts.iter().enumerate() {
        if let Some(ref meta) = host.bastion {
            if meta.provider_id == provider_id {
                existing_indices.insert(
                    HostSyncKey::new(&meta.external_asset_id, meta.account_name.as_deref()),
                    idx,
                );
            }
        }
    }

    let mut seen_keys: HashSet<HostSyncKey> = HashSet::new();

    for item in &incoming.hosts {
        let key = HostSyncKey::new(&item.external_asset_id, item.account_name.as_deref());
        if !seen_keys.insert(key.clone()) {
            continue;
        }

        let desired_group_id = item
            .group_external_id
            .as_ref()
            .and_then(|ext| ext_to_group_id.get(ext).cloned())
            .or_else(|| root_group_id.clone());
        let desired_user = item
            .account_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("root")
            .to_string();
        let incoming_synced_tags = normalize_synced_tags(&item.tags);

        if let Some(&idx) = existing_indices.get(&key) {
            let host = &mut vault.hosts[idx];
            let prev_meta = host.bastion.clone();
            let prev_synced_tags = prev_meta
                .as_ref()
                .map(|m| m.synced_tags.clone())
                .unwrap_or_default();

            let keep_local_name = prev_meta
                .as_ref()
                .and_then(|m| m.local_name_override)
                .unwrap_or(false);
            let keep_local_group = prev_meta
                .as_ref()
                .and_then(|m| m.local_group_override)
                .unwrap_or(false)
                && host
                    .group_id
                    .as_ref()
                    .is_some_and(|gid| existing_group_ids.contains(gid));

            let next_name = if keep_local_name {
                host.name.clone()
            } else {
                item.name.clone()
            };
            let next_group_id = if keep_local_group {
                host.group_id.clone()
            } else {
                desired_group_id
            };
            let next_tags = merge_tags(&host.tags, &prev_synced_tags, &incoming_synced_tags);

            let next_meta = HostBastionMeta {
                provider_kind,
                provider_id: provider_id.to_string(),
                external_asset_id: item.external_asset_id.clone(),
                remote_target_hint: item.remote_target_hint.clone(),
                account_name: item.account_name.clone(),
                account_alias: item.account_alias.clone(),
                org_id: item.org_id.clone(),
                org_name: item.org_name.clone(),
                protocols: item.protocols.clone(),
                sftp_allowed: item.sftp_allowed,
                port_forward_allowed: item.port_forward_allowed,
                disambiguate_by_id: item.disambiguate_by_id,
                sync_state: HostSyncState::Synced,
                last_synced_at: Some(opts.now_iso.clone()),
                local_name_override: prev_meta.as_ref().and_then(|m| m.local_name_override),
                local_group_override: prev_meta.as_ref().and_then(|m| m.local_group_override),
                synced_tags: incoming_synced_tags,
            };

            let meta_changed = match &prev_meta {
                Some(prev) => {
                    prev.provider_kind != next_meta.provider_kind
                        || prev.remote_target_hint != next_meta.remote_target_hint
                        || prev.account_name != next_meta.account_name
                        || prev.account_alias != next_meta.account_alias
                        || prev.org_id != next_meta.org_id
                        || prev.org_name != next_meta.org_name
                        || prev.protocols != next_meta.protocols
                        || prev.sftp_allowed != next_meta.sftp_allowed
                        || prev.port_forward_allowed != next_meta.port_forward_allowed
                        || prev.disambiguate_by_id != next_meta.disambiguate_by_id
                        || prev.sync_state != next_meta.sync_state
                        || prev.synced_tags != next_meta.synced_tags
                }
                None => true,
            };

            let host_changed = host.name != next_name
                || host.user != desired_user
                || host.hostname != item.address
                || host.port != item.port
                || host.os != item.os
                || host.tags != next_tags
                || host.group_id != next_group_id
                || meta_changed;

            host.name = next_name;
            host.user = desired_user;
            host.hostname = item.address.clone();
            host.port = item.port;
            host.os = item.os.clone();
            host.tags = next_tags;
            host.group_id = next_group_id;
            host.bastion = Some(next_meta);

            if host_changed {
                host.updated_at = Some(opts.now_iso.clone());
                summary.updated += 1;
            } else {
                summary.unchanged += 1;
            }
        } else {
            let host_id = deterministic_id(
                "bh",
                &[
                    provider_id,
                    &item.external_asset_id,
                    item.account_name.as_deref().unwrap_or(""),
                ],
            );
            let meta = HostBastionMeta {
                provider_kind,
                provider_id: provider_id.to_string(),
                external_asset_id: item.external_asset_id.clone(),
                remote_target_hint: item.remote_target_hint.clone(),
                account_name: item.account_name.clone(),
                account_alias: item.account_alias.clone(),
                org_id: item.org_id.clone(),
                org_name: item.org_name.clone(),
                protocols: item.protocols.clone(),
                sftp_allowed: item.sftp_allowed,
                port_forward_allowed: item.port_forward_allowed,
                disambiguate_by_id: item.disambiguate_by_id,
                sync_state: HostSyncState::Synced,
                last_synced_at: Some(opts.now_iso.clone()),
                local_name_override: None,
                local_group_override: None,
                synced_tags: incoming_synced_tags.clone(),
            };
            vault.hosts.push(Host {
                id: host_id,
                name: item.name.clone(),
                user: desired_user,
                hostname: item.address.clone(),
                port: item.port,
                os: item.os.clone(),
                tags: incoming_synced_tags,
                last_used: None,
                group_id: desired_group_id,
                auth_method: None,
                password: None,
                ssh_key_id: None,
                show_status_in_dashboard: Some(true),
                working_directory: None,
                default_sftp_path: None,
                updated_at: Some(opts.now_iso.clone()),
                sync_server: None,
                resilient_session: None,
                bastion: Some(meta),
            });
            summary.added += 1;
        }
    }

    // Handle missing hosts for this provider.
    let mut retained_hosts = Vec::with_capacity(vault.hosts.len());
    for mut host in vault.hosts.drain(..) {
        let missing_from_provider = match &host.bastion {
            Some(meta) if meta.provider_id == provider_id => {
                let key = HostSyncKey::new(&meta.external_asset_id, meta.account_name.as_deref());
                !seen_keys.contains(&key)
            }
            _ => false,
        };

        if !missing_from_provider {
            retained_hosts.push(host);
            continue;
        }

        if opts.remove_missing && host.sync_server != Some(true) {
            summary.removed += 1;
            summary.removed_host_ids.push(host.id);
        } else {
            if let Some(ref mut meta) = host.bastion {
                if meta.sync_state != HostSyncState::Stale {
                    meta.sync_state = HostSyncState::Stale;
                    host.updated_at = Some(opts.now_iso.clone());
                    summary.updated += 1;
                } else {
                    summary.unchanged += 1;
                }
            }
            retained_hosts.push(host);
        }
    }
    vault.hosts = retained_hosts;

    // Prune stale synced groups no longer present in incoming_groups or holding any hosts.
    let mut valid_ext_ids: HashSet<String> = incoming
        .groups
        .iter()
        .map(|g| g.external_id.clone())
        .collect();
    if has_any_content {
        valid_ext_ids.insert(PROVIDER_ROOT_EXTERNAL_ID.to_string());
    }
    prune_stale_groups(vault, provider_id, &valid_ext_ids, &mut summary);

    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bastion::SyncedHost;
    use crate::model::hosts::OsKind;

    fn sample_synced_host(
        asset_id: &str,
        name: &str,
        address: &str,
        account: Option<&str>,
        group_ext: Option<&str>,
        tags: Vec<&str>,
    ) -> SyncedHost {
        SyncedHost {
            external_asset_id: asset_id.into(),
            name: name.into(),
            address: address.into(),
            port: 22,
            os: OsKind::Ubuntu,
            account_name: account.map(str::to_string),
            account_alias: None,
            group_external_id: group_ext.map(str::to_string),
            remote_target_hint: Some(address.into()),
            org_id: None,
            org_name: None,
            protocols: vec!["ssh/22".into(), "sftp".into()],
            sftp_allowed: Some(true),
            port_forward_allowed: None,
            disambiguate_by_id: false,
            tags: tags.into_iter().map(str::to_string).collect(),
        }
    }

    fn manual_host(id: &str, name: &str) -> Host {
        Host {
            id: id.into(),
            name: name.into(),
            user: "ubuntu".into(),
            hostname: "manual.example.com".into(),
            port: 22,
            os: OsKind::Ubuntu,
            tags: vec![],
            last_used: None,
            group_id: None,
            auth_method: None,
            password: None,
            ssh_key_id: None,
            show_status_in_dashboard: None,
            working_directory: None,
            default_sftp_path: None,
            updated_at: None,
            sync_server: None,
            resilient_session: None,
            bastion: None,
        }
    }

    #[test]
    fn initial_sync_and_idempotent_resync() {
        let mut vault = HostsVault {
            hosts: vec![manual_host("h-manual", "Manual Box")],
            ..Default::default()
        };

        let incoming = SyncHostsOutput {
            groups: vec![
                SyncedGroup {
                    external_id: "n-root".into(),
                    external_key: Some("1".into()),
                    name: "Default".into(),
                    parent_external_id: None,
                },
                SyncedGroup {
                    external_id: "n-prod".into(),
                    external_key: Some("1:2".into()),
                    name: "Production".into(),
                    parent_external_id: Some("n-root".into()),
                },
            ],
            hosts: vec![
                sample_synced_host(
                    "a-1",
                    "web-01",
                    "10.0.1.10",
                    Some("ops"),
                    Some("n-prod"),
                    vec!["web"],
                ),
                sample_synced_host(
                    "a-2",
                    "db-01",
                    "10.0.1.11",
                    Some("postgres"),
                    Some("n-prod"),
                    vec!["db"],
                ),
            ],
            warnings: vec![],
        };

        let first = reconcile_synced_hosts(
            &mut vault,
            "prov-1",
            BastionProviderKind::Jumpserver,
            "Corp JumpServer",
            &incoming,
            &SyncReconcileOptions {
                remove_missing: true,
                now_iso: "2026-01-01T00:00:00Z".into(),
            },
        );
        assert_eq!(first.added, 2);
        assert_eq!(first.updated, 0);
        assert_eq!(first.removed, 0);
        assert_eq!(first.groups_added, 3); // provider root + 2 synced nodes
        assert_eq!(vault.hosts.len(), 3); // manual + 2 synced

        // Re-running with identical data must be strictly idempotent.
        let second = reconcile_synced_hosts(
            &mut vault,
            "prov-1",
            BastionProviderKind::Jumpserver,
            "Corp JumpServer",
            &incoming,
            &SyncReconcileOptions {
                remove_missing: true,
                now_iso: "2026-01-01T00:05:00Z".into(),
            },
        );
        assert_eq!(second.added, 0);
        assert_eq!(second.updated, 0);
        assert_eq!(second.removed, 0);
        assert_eq!(second.unchanged, 2);
        assert_eq!(second.groups_added, 0);
        assert_eq!(second.groups_updated, 0);
    }

    #[test]
    fn resync_updates_remote_fields_while_preserving_local_customizations() {
        let mut vault = HostsVault::default();
        let initial = SyncHostsOutput {
            groups: vec![SyncedGroup {
                external_id: "n-1".into(),
                external_key: Some("1".into()),
                name: "Prod".into(),
                parent_external_id: None,
            }],
            hosts: vec![sample_synced_host(
                "a-1",
                "web-01",
                "10.0.1.10",
                Some("ops"),
                Some("n-1"),
                vec!["tier-1"],
            )],
            warnings: vec![],
        };
        reconcile_synced_hosts(
            &mut vault,
            "prov-1",
            BastionProviderKind::Jumpserver,
            "Corp JMS",
            &initial,
            &SyncReconcileOptions {
                remove_missing: true,
                now_iso: "2026-01-01T00:00:00Z".into(),
            },
        );

        // User adds local tag, working_directory, default_sftp_path, custom name + override flag, and custom group.
        vault.groups.push(HostGroup {
            id: "g-user".into(),
            name: "My Favorites".into(),
            parent_id: None,
            updated_at: None,
            bastion: None,
        });
        let h = &mut vault.hosts[0];
        let original_id = h.id.clone();
        h.name = "My Custom Web".into();
        h.tags.push("local-pinned".into());
        h.working_directory = Some("/srv/app".into());
        h.default_sftp_path = Some("/srv/app/logs".into());
        h.last_used = Some("2026-01-01T01:00:00Z".into());
        h.group_id = Some("g-user".into());
        h.bastion.as_mut().unwrap().local_name_override = Some(true);
        h.bastion.as_mut().unwrap().local_group_override = Some(true);

        // Remote changes IP, port, and synced tags; local customizations must survive.
        let mut updated_remote = sample_synced_host(
            "a-1",
            "web-01-renamed-remotely",
            "10.0.1.99",
            Some("ops"),
            Some("n-1"),
            vec!["tier-2"],
        );
        updated_remote.port = 2202;

        let diff = reconcile_synced_hosts(
            &mut vault,
            "prov-1",
            BastionProviderKind::Jumpserver,
            "Corp JMS",
            &SyncHostsOutput {
                groups: initial.groups,
                hosts: vec![updated_remote],
                warnings: vec![],
            },
            &SyncReconcileOptions {
                remove_missing: true,
                now_iso: "2026-01-01T02:00:00Z".into(),
            },
        );
        assert_eq!(diff.updated, 1);
        assert_eq!(diff.added, 0);

        let h = &vault.hosts[0];
        assert_eq!(h.id, original_id);
        assert_eq!(h.name, "My Custom Web");
        assert_eq!(h.hostname, "10.0.1.99");
        assert_eq!(h.port, 2202);
        assert_eq!(h.group_id.as_deref(), Some("g-user"));
        assert_eq!(h.working_directory.as_deref(), Some("/srv/app"));
        assert_eq!(h.default_sftp_path.as_deref(), Some("/srv/app/logs"));
        assert_eq!(h.last_used.as_deref(), Some("2026-01-01T01:00:00Z"));
        assert!(h.tags.contains(&"tier-2".to_string()));
        assert!(h.tags.contains(&"local-pinned".to_string()));
        assert!(!h.tags.contains(&"tier-1".to_string()));
    }

    #[test]
    fn missing_hosts_and_groups_are_removed_or_marked_stale_without_touching_manual_hosts() {
        let mut vault = HostsVault {
            hosts: vec![manual_host("h-manual", "Manual")],
            ..Default::default()
        };
        let initial = SyncHostsOutput {
            groups: vec![SyncedGroup {
                external_id: "n-1".into(),
                external_key: Some("1".into()),
                name: "OldNode".into(),
                parent_external_id: None,
            }],
            hosts: vec![
                sample_synced_host("a-1", "keep", "10.0.0.1", Some("root"), Some("n-1"), vec![]),
                sample_synced_host("a-2", "drop", "10.0.0.2", Some("root"), Some("n-1"), vec![]),
            ],
            warnings: vec![],
        };
        reconcile_synced_hosts(
            &mut vault,
            "prov-1",
            BastionProviderKind::Jumpserver,
            "JMS",
            &initial,
            &SyncReconcileOptions {
                remove_missing: true,
                now_iso: "2026-01-01T00:00:00Z".into(),
            },
        );
        assert_eq!(vault.hosts.len(), 3);

        // When remove_missing = false, missing host becomes Stale instead of deleted.
        let keep_only = SyncHostsOutput {
            groups: vec![],
            hosts: vec![sample_synced_host(
                "a-1",
                "keep",
                "10.0.0.1",
                Some("root"),
                None,
                vec![],
            )],
            warnings: vec![],
        };
        let stale_diff = reconcile_synced_hosts(
            &mut vault,
            "prov-1",
            BastionProviderKind::Jumpserver,
            "JMS",
            &keep_only,
            &SyncReconcileOptions {
                remove_missing: false,
                now_iso: "2026-01-01T01:00:00Z".into(),
            },
        );
        assert_eq!(stale_diff.removed, 0);
        let dropped = vault.hosts.iter().find(|h| h.name == "drop").unwrap();
        assert_eq!(
            dropped.bastion.as_ref().unwrap().sync_state,
            HostSyncState::Stale
        );

        // When remove_missing = true, stale host & unused synced group are pruned, manual stays.
        let remove_diff = reconcile_synced_hosts(
            &mut vault,
            "prov-1",
            BastionProviderKind::Jumpserver,
            "JMS",
            &keep_only,
            &SyncReconcileOptions {
                remove_missing: true,
                now_iso: "2026-01-01T02:00:00Z".into(),
            },
        );
        assert_eq!(remove_diff.removed, 1);
        assert_eq!(remove_diff.groups_removed, 1);
        assert!(vault.hosts.iter().any(|h| h.id == "h-manual"));
        assert!(vault.hosts.iter().any(|h| h.name == "keep"));
        assert!(!vault.hosts.iter().any(|h| h.name == "drop"));
    }
}
