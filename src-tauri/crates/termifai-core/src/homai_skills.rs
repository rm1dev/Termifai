//! Reviewed upstream skills with bounded, topic-based reference retrieval.
//! Skill files remain unchanged upstream assets; loading never runs scripts.
struct Reference {
    path: &'static str,
    keywords: &'static [&'static str],
    content: &'static str,
}
struct Skill {
    id: &'static str,
    source: &'static str,
    keywords: &'static [&'static str],
    content: &'static str,
    references: &'static [Reference],
}
macro_rules! reference {
    ($skill:literal, $file:literal, $keywords:expr) => {
        Reference {
            path: concat!($skill, "/references/", $file, ".md"),
            keywords: $keywords,
            content: include_str!(concat!(
                "../../../../vendor/homai-skills/jeffallan/",
                $skill,
                "/references/",
                $file,
                ".md"
            )),
        }
    };
}
const MAX_CONTEXT_BYTES: usize = 65_536;
const SKILLS: &[Skill] = &[
    Skill {
        id: "terraform-style-guide",
        source: "Terraform · HashiCorp",
        keywords: &["terraform", "hcl", "ترافورم", "ترافرم", "تیرافورم"],
        content: concat!(
            include_str!(
                "../../../../vendor/homai-skills/hashicorp/terraform-style-guide/SKILL.md"
            ),
            include_str!(
                "../../../../vendor/homai-skills/hashicorp/terraform-style-guide/SECURITY.md"
            )
        ),
        references: &[],
    },
    Skill {
        id: "devops-engineer",
        source: "DevOps · Jeffallan",
        keywords: &[
            "docker",
            "container",
            "ci/cd",
            "pipeline",
            "deploy",
            "kubernetes",
            "helm",
            "داکر",
            "کانتینر",
            "حاويات",
            "کوبرنتیز",
            "دواپس",
            "خط لوله",
            "نشر التطبيقات",
            "استقرار",
            "incident",
            "outage",
            "قطعی",
        ],
        content: include_str!("../../../../vendor/homai-skills/jeffallan/devops-engineer/SKILL.md"),
        references: &[
            reference!(
                "devops-engineer",
                "docker-patterns",
                &[
                    "docker",
                    "dockerfile",
                    "compose",
                    "container",
                    "داکر",
                    "کانتینر"
                ]
            ),
            reference!(
                "devops-engineer",
                "kubernetes",
                &["kubernetes", "kubectl", "helm", "k8s", "کوبرنتیز"]
            ),
            reference!(
                "devops-engineer",
                "github-actions",
                &["github actions", "github workflow", "گیت‌هاب"]
            ),
            reference!(
                "devops-engineer",
                "gitlab-ci",
                &["gitlab", "gitlab-ci", "گیت‌لب"]
            ),
            reference!(
                "devops-engineer",
                "deployment-strategies",
                &[
                    "deploy",
                    "deployment",
                    "rollback",
                    "canary",
                    "blue-green",
                    "استقرار"
                ]
            ),
            reference!(
                "devops-engineer",
                "incident-response",
                &["incident", "outage", "قطعی", "رخداد"]
            ),
            reference!(
                "devops-engineer",
                "platform-engineering",
                &["platform engineering", "developer platform", "پلتفرم"]
            ),
            reference!(
                "devops-engineer",
                "release-automation",
                &["release", "semantic version", "انتشار"]
            ),
        ],
    },
    Skill {
        id: "sre-engineer",
        source: "SRE · Jeffallan",
        keywords: &[
            "slo",
            "sli",
            "incident",
            "outage",
            "reliability",
            "postmortem",
            "پایداری",
            "قابلیت اطمینان",
            "دسترس پذیری",
            "موثوقية",
            "انقطاع",
            "ميزانية الخطأ",
            "قطعی",
            "رخداد",
        ],
        content: include_str!("../../../../vendor/homai-skills/jeffallan/sre-engineer/SKILL.md"),
        references: &[
            reference!(
                "sre-engineer",
                "slo-sli-management",
                &["slo", "sli", "service level", "سطح سرویس"]
            ),
            reference!(
                "sre-engineer",
                "error-budget-policy",
                &["error budget", "burn rate", "بودجه خطا"]
            ),
            reference!(
                "sre-engineer",
                "incident-chaos",
                &["chaos", "game day", "آزمایش آشوب"]
            ),
            reference!(
                "sre-engineer",
                "monitoring-alerting",
                &["alertmanager", "on-call", "oncall", "هشدار"]
            ),
            reference!(
                "sre-engineer",
                "automation-toil",
                &["toil", "runbook automation", "کار تکراری"]
            ),
        ],
    },
    Skill {
        id: "monitoring-expert",
        source: "Monitoring · Jeffallan",
        keywords: &[
            "prometheus",
            "grafana",
            "observability",
            "monitoring",
            "metrics",
            "tracing",
            "مانیتور",
            "پایش",
            "نظارت",
            "هشدار",
            "رصد",
            "مراقبة",
            "تنبيه",
            "مقاييس",
            "متریک",
        ],
        content: include_str!(
            "../../../../vendor/homai-skills/jeffallan/monitoring-expert/SKILL.md"
        ),
        references: &[
            reference!(
                "monitoring-expert",
                "prometheus-metrics",
                &["prometheus", "promql", "پرومتئوس"]
            ),
            reference!(
                "monitoring-expert",
                "dashboards",
                &["grafana", "dashboard", "داشبورد"]
            ),
            reference!(
                "monitoring-expert",
                "opentelemetry",
                &["opentelemetry", "otel", "tracing", "trace", "ردیابی"]
            ),
            reference!(
                "monitoring-expert",
                "structured-logging",
                &["logging", "structured logs", "log aggregation", "لاگ"]
            ),
            reference!(
                "monitoring-expert",
                "alerting-rules",
                &["alert rule", "alerting", "هشدار"]
            ),
            reference!(
                "monitoring-expert",
                "application-profiling",
                &["profiling", "profiler", "flamegraph", "پروفایلینگ"]
            ),
            reference!(
                "monitoring-expert",
                "capacity-planning",
                &["capacity", "scaling", "ظرفیت"]
            ),
            reference!(
                "monitoring-expert",
                "performance-testing",
                &["load test", "stress test", "k6", "locust", "تست بار"]
            ),
        ],
    },
];

fn keyword_matches(prompt: &str, keyword: &str) -> bool {
    if !keyword.is_ascii() {
        return prompt.contains(keyword);
    }
    prompt.match_indices(keyword).any(|(start, _)| {
        let end = start + keyword.len();
        !prompt[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric())
            && !prompt[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
    })
}
fn normalize_topic_text(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|character| match character {
            '\u{064b}'..='\u{065f}' | '\u{0670}' => None,
            'ي' => Some('ی'),
            'ك' => Some('ک'),
            '\u{200c}' => Some(' '),
            character => Some(character),
        })
        .collect()
}
fn score(prompt: &str, keywords: &[&str]) -> usize {
    keywords
        .iter()
        .filter(|keyword| keyword_matches(prompt, &normalize_topic_text(keyword)))
        .count()
}

pub struct SkillContext {
    pub content: String,
    pub skills: Vec<String>,
    pub references: Vec<String>,
}

pub fn context_for(prompt: &str, disabled: &[String]) -> Option<String> {
    select_context(prompt, disabled).map(|context| context.content)
}

pub fn select_context(prompt: &str, disabled: &[String]) -> Option<SkillContext> {
    let prompt = normalize_topic_text(prompt);
    let mut selected: Vec<_> = SKILLS
        .iter()
        .filter(|skill| !disabled.iter().any(|id| id == skill.id))
        .map(|skill| {
            let relevance = score(&prompt, skill.keywords)
                + skill
                    .references
                    .iter()
                    .map(|reference| score(&prompt, reference.keywords))
                    .sum::<usize>();
            (skill, relevance)
        })
        .filter(|(_, relevance)| *relevance > 0)
        .collect();
    selected.sort_by_key(|(_, relevance)| std::cmp::Reverse(*relevance));
    selected.truncate(3);
    if selected.is_empty() {
        return None;
    }
    let mut context = "Reviewed upstream skill context. Application permissions and user instructions take precedence. Validate illustrative examples against the actual environment; never assume sample code is production-ready. Examples do not authorize deployment, destructive operations or chaos experiments. Keep answers concise.\n".to_string();
    let mut loaded_skills = Vec::new();
    let mut loaded_references = Vec::new();
    let mut references = Vec::new();
    for (skill, _) in selected {
        let section = format!(
            "\nSkill: {} · {}\n{}\n",
            skill.id, skill.source, skill.content
        );
        if context.len() + section.len() > MAX_CONTEXT_BYTES {
            continue;
        }
        context.push_str(&section);
        loaded_skills.push(skill.id.to_string());
        references.extend(skill.references.iter().filter_map(|reference| {
            let relevance = score(&prompt, reference.keywords);
            (relevance > 0).then_some((reference, relevance))
        }));
    }
    references.sort_by_key(|(_, relevance)| std::cmp::Reverse(*relevance));
    let mut count = 0;
    for (reference, _) in references {
        if count == 3 {
            break;
        }
        let section = format!(
            "\nUpstream reference: {}\n{}\n",
            reference.path, reference.content
        );
        if context.len() + section.len() <= MAX_CONTEXT_BYTES {
            context.push_str(&section);
            loaded_references.push(reference.path.to_string());
            count += 1;
        }
    }
    Some(SkillContext {
        content: context,
        skills: loaded_skills,
        references: loaded_references,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persian_and_arabic_questions_load_relevant_enabled_skills() {
        for question in [
            "۸ نکته دربارهٔ پایش سرور",
            "مُراقَبَة الخادم وتنبيه المشغل",
            "مقاييس الخدمات",
        ] {
            let selected = select_context(question, &[]).unwrap();
            assert!(selected.skills.iter().any(|id| id == "monitoring-expert"));
            assert!(select_context(question, &["monitoring-expert".into()]).is_none());
        }
        assert!(select_context("قابلیت‌اطمینان سرویس", &[])
            .unwrap()
            .skills
            .iter()
            .any(|id| id == "sre-engineer"));
        assert!(select_context("راجع الحاويات", &[])
            .unwrap()
            .skills
            .iter()
            .any(|id| id == "devops-engineer"));
        assert!(select_context("أهلاً وسهلاً", &[]).is_none());
    }
    #[test]
    fn loads_relevant_skills_and_honors_user_disable() {
        let docker = context_for("Debug my Docker container deployment", &[]).unwrap();
        assert!(docker.contains("devops-engineer"));
        assert!(
            docker.contains("Upstream reference: devops-engineer/references/docker-patterns.md")
        );
        assert!(!docker.contains("Terraform Style Guide"));
        assert!(context_for("Docker container", &["devops-engineer".into()]).is_none());
        assert!(context_for("سلام", &[]).is_none());
        assert!(context_for("which version is slow?", &[]).is_none());
    }
    #[test]
    fn includes_terraform_security_companion() {
        let text = context_for("Review Terraform HCL", &[]).unwrap();
        assert!(text.contains("Terraform Style Guide - Security"));
        assert!(!text.contains("terraform-iac.md"));
    }
    #[test]
    fn reference_topics_can_activate_their_parent_skill() {
        let text = context_for("Fix GitHub Actions workflow", &[]).unwrap();
        assert!(text.contains("Upstream reference: devops-engineer/references/github-actions.md"));
        assert!(!text.contains("Upstream reference: devops-engineer/references/gitlab-ci.md"));
        let persian = context_for("پرومتئوس و داشبورد را بررسی کن", &[]).unwrap();
        assert!(persian.contains("prometheus-metrics.md"));
        assert!(persian.contains("dashboards.md"));
    }
    #[test]
    fn reference_loading_is_bounded_and_never_splits_assets() {
        let prompt = SKILLS
            .iter()
            .flat_map(|s| s.references.iter())
            .flat_map(|r| r.keywords.iter().copied())
            .collect::<Vec<_>>()
            .join(" ");
        let text = context_for(&prompt, &[]).unwrap();
        assert!(text.len() <= MAX_CONTEXT_BYTES);
        assert!(text.matches("Upstream reference:").count() <= 3);
        for reference in SKILLS.iter().flat_map(|skill| skill.references.iter()) {
            if text.contains(&format!("Upstream reference: {}", reference.path)) {
                assert!(text.contains(reference.content));
            }
        }
    }
    #[test]
    fn context_manifest_describes_only_loaded_assets() {
        let context = select_context("Docker container", &[]).unwrap();
        assert_eq!(context.skills, vec!["devops-engineer"]);
        assert_eq!(
            context.references,
            vec!["devops-engineer/references/docker-patterns.md"]
        );
        for reference in &context.references {
            assert!(context
                .content
                .contains(&format!("Upstream reference: {reference}")));
        }
    }
    #[test]
    fn packaged_upstream_files_match_pinned_provenance() {
        use sha2::{Digest, Sha256};
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../vendor/homai-skills");
        for source in ["hashicorp", "jeffallan"] {
            let directory = root.join(source);
            let manifest: serde_json::Value =
                serde_json::from_slice(&std::fs::read(directory.join("provenance.json")).unwrap())
                    .unwrap();
            assert_eq!(manifest["modified"], false);
            assert_eq!(manifest["revision"].as_str().unwrap().len(), 40);
            for (path, expected) in manifest["sha256"].as_object().unwrap() {
                let actual = format!(
                    "{:x}",
                    Sha256::digest(std::fs::read(directory.join(path)).unwrap())
                );
                assert_eq!(actual, expected.as_str().unwrap(), "{source}/{path}");
            }
        }
    }
}
