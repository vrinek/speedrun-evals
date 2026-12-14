//! The benchmarks and models this build knows about. Both are compiled in, so a
//! given CLI version always runs exactly the same tasks against the same files.

use serde::Deserialize;
use speedrun_core::Suite;

const MODELS: &str = include_str!("../../../models.toml");
/// To add a benchmark: add a file under `benchmarks/` and one line here.
const SUITES: &[&str] = &[
    include_str!("../../../benchmarks/quick.toml"),
    include_str!("../../../benchmarks/hard.toml"),
];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub id: String,
    pub url: String,
    pub sha256: String,
    /// A llama.cpp built-in chat template, for files whose metadata has none.
    #[serde(default)]
    pub chat_template: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelFile {
    model: Vec<Model>,
}

pub fn models() -> Vec<Model> {
    toml::from_str::<ModelFile>(MODELS)
        .expect("models.toml is checked by the tests")
        .model
}

pub fn suites() -> Vec<Suite> {
    SUITES
        .iter()
        .map(|text| Suite::parse(text).expect("suites are checked by the tests"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_model_is_pinned_and_unique() {
        let models = models();
        assert!(!models.is_empty());
        let ids: HashSet<_> = models.iter().map(|m| &m.id).collect();
        assert_eq!(ids.len(), models.len(), "duplicate model id");
        for m in &models {
            assert!(
                m.id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c)),
                "{}",
                m.id
            );
            assert!(m.url.starts_with("https://"), "{}", m.id);
            assert!(
                m.url.contains("/resolve/") && !m.url.contains("/resolve/main/"),
                "{} must pin a commit",
                m.id
            );
            assert!(
                m.sha256.len() == 64 && m.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                "{}",
                m.id
            );
        }
    }

    #[test]
    fn llama_2_chat_gets_its_own_chat_template() {
        // Its GGUF has no template, and llama.cpp would fall back to ChatML.
        let llama2 = models().into_iter().find(|m| m.id == "llama-2-7b-chat-q4_k_m").unwrap();
        assert_eq!(llama2.chat_template.as_deref(), Some("llama2"));
    }

    #[test]
    fn chat_templates_are_built_in_names_not_jinja() {
        for m in models() {
            if let Some(name) = &m.chat_template {
                assert!(
                    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)),
                    "{}: {name}",
                    m.id
                );
            }
        }
    }

    #[test]
    fn every_suite_parses_and_names_are_unique() {
        let suites = suites();
        let names: HashSet<_> = suites.iter().map(|s| &s.name).collect();
        assert_eq!(names.len(), suites.len());
        assert!(suites.iter().all(|s| s.instructions.contains("ANSWER:")));
    }

    #[test]
    fn offers_quick_and_hard() {
        let names: Vec<_> = suites().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["quick", "hard"]);
    }

    #[test]
    fn quick_keeps_the_context_its_published_results_were_measured_with() {
        let quick = suites().into_iter().find(|s| s.name == "quick").unwrap();
        assert_eq!(quick.context_tokens, 8192);
    }

    #[test]
    fn every_prompt_leaves_room_for_the_whole_answer() {
        // A prompt that does not fit fails the request and aborts the run; one that
        // leaves less than max_tokens cuts answers short. Two bytes per token is a
        // pessimistic guess for English with many digits, and 100 tokens covers the
        // chat template.
        for suite in suites() {
            for task in &suite.tasks {
                let prompt_tokens = (task.prompt.len() + suite.instructions.len()) / 2 + 100;
                assert!(
                    prompt_tokens + suite.max_tokens as usize <= suite.context_tokens as usize,
                    "{} {}: about {prompt_tokens} prompt tokens",
                    suite.name,
                    task.id
                );
            }
        }
    }
}
