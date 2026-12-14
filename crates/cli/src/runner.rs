//! Runs a suite against a model and times every task.

use speedrun_core::{Suite, TaskResult};
use std::time::Instant;

#[derive(Debug)]
pub struct Completion {
    /// The answer, without the reasoning.
    pub text: String,
    /// Every generated token, reasoning included.
    pub output_tokens: u64,
    /// The thinking the runtime returned apart from the answer; empty if none.
    pub reasoning: String,
    /// The runtime's own count of the reasoning tokens, if it reports one.
    pub reasoning_tokens: Option<u64>,
}

/// Anything that can answer a prompt: the real inference server, or a fake in tests.
pub trait Completer {
    fn complete(&mut self, prompt: &str, max_tokens: u32) -> Result<Completion, String>;
    /// How many tokens `text` is in the model's own tokenizer, or `None` when the
    /// runtime has no way to say.
    fn count_tokens(&mut self, text: &str) -> Result<Option<u64>, String>;
}

/// Runs every task in order. A failed request aborts the run: a broken server
/// must not be recorded as the model getting the answer wrong.
pub fn run_suite(
    suite: &Suite,
    model: &mut dyn Completer,
    mut on_task: impl FnMut(&TaskResult),
) -> Result<Vec<TaskResult>, String> {
    let mut results = Vec::new();
    for task in &suite.tasks {
        let start = Instant::now();
        let completion = model
            .complete(&format!("{}\n\n{}", task.prompt, suite.instructions), suite.max_tokens)
            .map_err(|e| format!("task {}: {e}", task.id))?;
        let wall_ms = start.elapsed().as_millis() as u64;
        // Counted after the clock stops: the extra request is not the model's time.
        let reasoning_tokens = match completion.reasoning_tokens {
            Some(n) => Some(n),
            None if completion.reasoning.is_empty() => Some(0),
            None => model
                .count_tokens(&completion.reasoning)
                .map_err(|e| format!("task {}: counting reasoning tokens: {e}", task.id))?,
        };
        let result = TaskResult {
            id: task.id.clone(),
            passed: task.passed(&completion.text),
            wall_ms,
            output_tokens: completion.output_tokens,
            // Tokenizing the returned text again can come out a token off what the
            // model generated; the reasoning is never more than the whole output.
            // `None`: there was reasoning, but the runtime could not count it.
            reasoning_tokens: reasoning_tokens.map(|n| n.min(completion.output_tokens)),
        };
        on_task(&result);
        results.push(result);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread::sleep, time::Duration};

    struct Fake(Vec<Result<&'static str, &'static str>>);

    impl Completer for Fake {
        fn complete(&mut self, prompt: &str, max_tokens: u32) -> Result<Completion, String> {
            assert!(prompt == "p\n\nsys" || prompt == "q\n\nsys", "{prompt}");
            assert_eq!(max_tokens, 99);
            sleep(Duration::from_millis(15));
            let text = self.0.remove(0)?;
            Ok(Completion {
                text: text.into(),
                output_tokens: 7,
                reasoning: String::new(),
                reasoning_tokens: None,
            })
        }

        fn count_tokens(&mut self, _: &str) -> Result<Option<u64>, String> {
            panic!("there is no reasoning to count")
        }
    }

    /// Answers every task after reasoning, and counts one token per word with a
    /// slow tokenizer, so the test sees whether counting lands on the clock.
    struct Reasoner {
        reasoning: &'static str,
        reported: Option<u64>,
        counted: u32,
    }

    impl Completer for Reasoner {
        fn complete(&mut self, _: &str, _: u32) -> Result<Completion, String> {
            Ok(Completion {
                text: "ANSWER: 1".into(),
                output_tokens: 5,
                reasoning: self.reasoning.into(),
                reasoning_tokens: self.reported,
            })
        }

        fn count_tokens(&mut self, text: &str) -> Result<Option<u64>, String> {
            self.counted += 1;
            sleep(Duration::from_millis(50));
            Ok(Some(text.split_whitespace().count() as u64))
        }
    }

    fn reasoner(reasoning: &'static str, reported: Option<u64>) -> Reasoner {
        Reasoner {
            reasoning,
            reported,
            counted: 0,
        }
    }

    #[test]
    fn counts_the_reasoning_after_the_clock_stops() {
        let mut model = reasoner("two plus two", None);
        let results = run_suite(&suite(), &mut model, |_| {}).unwrap();
        assert_eq!(model.counted, 2);
        assert!(results.iter().all(|r| r.reasoning_tokens == Some(3)));
        assert!(results.iter().all(|r| r.wall_ms < 50), "{results:?}");
    }

    #[test]
    fn uses_the_runtimes_own_count_when_it_reports_one() {
        let mut model = reasoner("two plus two", Some(4));
        let results = run_suite(&suite(), &mut model, |_| {}).unwrap();
        assert_eq!(model.counted, 0);
        assert!(results.iter().all(|r| r.reasoning_tokens == Some(4)));
    }

    #[test]
    fn no_reasoning_is_zero_reasoning_tokens() {
        let results = run_suite(&suite(), &mut Fake(vec![Ok("ANSWER: 1"), Ok("ANSWER: 2")]), |_| {}).unwrap();
        assert!(results.iter().all(|r| r.reasoning_tokens == Some(0)));
    }

    #[test]
    fn reasoning_is_never_counted_as_more_than_the_whole_output() {
        let mut model = reasoner("one two three four five six", None);
        let results = run_suite(&suite(), &mut model, |_| {}).unwrap();
        assert!(results.iter().all(|r| r.reasoning_tokens == Some(5)));
    }

    /// A runtime that reasons but has no way to count tokens.
    struct NoTokenizer;

    impl Completer for NoTokenizer {
        fn complete(&mut self, _: &str, _: u32) -> Result<Completion, String> {
            Ok(Completion {
                text: "ANSWER: 1".into(),
                output_tokens: 5,
                reasoning: "two plus two".into(),
                reasoning_tokens: None,
            })
        }

        fn count_tokens(&mut self, _: &str) -> Result<Option<u64>, String> {
            Ok(None)
        }
    }

    #[test]
    fn reasoning_stays_uncounted_when_the_runtime_cannot_count_it() {
        let results = run_suite(&suite(), &mut NoTokenizer, |_| {}).unwrap();
        assert!(
            results
                .iter()
                .all(|r| r.reasoning_tokens.is_none() && r.output_tokens == 5)
        );
    }

    fn suite() -> Suite {
        Suite::parse(
            "name='s'\nversion=1\ninstructions='sys'\nmax_tokens=99\ncontext_tokens=999\n\
             [[task]]\nid='a'\nprompt='p'\nanswer='1'\n[[task]]\nid='b'\nprompt='q'\nanswer='2'\n",
        )
        .unwrap()
    }

    #[test]
    fn scores_and_times_each_task() {
        let mut seen = 0;
        let results = run_suite(&suite(), &mut Fake(vec![Ok("ANSWER: 1"), Ok("ANSWER: 9")]), |_| {
            seen += 1
        })
        .unwrap();
        assert_eq!(seen, 2);
        assert_eq!(
            results.iter().map(|r| (r.id.as_str(), r.passed)).collect::<Vec<_>>(),
            [("a", true), ("b", false)]
        );
        assert!(results.iter().all(|r| r.wall_ms >= 15 && r.output_tokens == 7));
    }

    #[test]
    fn a_failed_request_aborts_the_run() {
        let err = run_suite(&suite(), &mut Fake(vec![Ok("ANSWER: 1"), Err("boom")]), |_| {}).unwrap_err();
        assert!(err.contains("boom") && err.contains("b"), "{err}");
    }
}
