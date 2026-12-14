//! Starts a runtime's server for one model and talks to it over the OpenAI API.
//! The binaries come from the Nix flake, which is what pins their versions.

use crate::runner::{Completer, Completion};
use serde_json::{Value, json};
use std::{
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

/// The program that runs the model.
#[derive(Clone, Copy, Debug, PartialEq, clap::ValueEnum)]
pub enum Engine {
    #[value(name = "llama.cpp")]
    LlamaCpp,
    /// Upstream gufo. Pinned by the flake's `with-gufo` package: it is a ROCm build
    /// for AMD Strix Halo GPUs and does not run anywhere else.
    Gufo,
    /// The mikealanni fork of gufo, same limits.
    #[value(name = "gufo-mikealanni")]
    GufoMikealanni,
}

impl Engine {
    /// The name recorded in results.
    pub fn name(self) -> &'static str {
        match self {
            Engine::LlamaCpp => "llama.cpp",
            Engine::Gufo => "gufo",
            Engine::GufoMikealanni => "gufo-mikealanni",
        }
    }

    fn binary(self) -> &'static str {
        match self {
            Engine::LlamaCpp => "llama-server",
            Engine::Gufo => "gufo",
            Engine::GufoMikealanni => "gufo-mikealanni",
        }
    }

    /// Every layer on the GPU, one request at a time, and the suite's own context
    /// window so that runs of one suite compare.
    /// `chat_template` names one of llama.cpp's built-in templates, for model files
    /// that carry none.
    fn args(
        self,
        model: &Path,
        port: u16,
        context_tokens: u32,
        chat_template: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let (model, port) = (model.display().to_string(), port.to_string());
        let context = context_tokens.to_string();
        let mut args: Vec<&str> = match self {
            Engine::LlamaCpp => vec![
                "--model",
                &model,
                "--host",
                "127.0.0.1",
                "--port",
                &port,
                "--gpu-layers",
                "999",
                "--ctx-size",
                &context,
                "--parallel",
                "1",
            ],
            Engine::Gufo | Engine::GufoMikealanni => vec![
                "serve",
                "--host",
                "127.0.0.1",
                "--port",
                &port,
                "--sessions",
                "1",
                "llm",
                "-m",
                &model,
                "--served-model-name",
                MODEL_NAME,
                "-c",
                &context,
            ],
        };
        if let Some(name) = chat_template {
            match self {
                // Built-in names only work without Jinja; with it the name is
                // read as the template source itself.
                Engine::LlamaCpp => args.extend(["--no-jinja", "--chat-template", name]),
                Engine::Gufo | Engine::GufoMikealanni => {
                    return Err(format!(
                        "this model needs the {name} chat template, which gufo cannot be given; use llama.cpp"
                    ));
                }
            }
        }
        Ok(args.into_iter().map(String::from).collect())
    }

    /// A path that answers 200 once the model is loaded.
    fn ready_path(self) -> &'static str {
        match self {
            Engine::LlamaCpp => "/health",
            Engine::Gufo | Engine::GufoMikealanni => "/v1/models",
        }
    }

    fn parse_version(self, output: &str) -> Option<String> {
        let prefix = match self {
            Engine::LlamaCpp => "version:",
            Engine::Gufo | Engine::GufoMikealanni => "gufo version",
        };
        output
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .map(|v| v.trim().to_string())
    }

    /// The runtime version recorded in results, e.g. `6123 (abc1234)`.
    pub fn version(self) -> Result<String, String> {
        let binary = self.binary();
        let out = Command::new(binary)
            .arg("--version")
            .output()
            .map_err(|e| format!("could not run {binary}: {e}"))?;
        // llama-server prints its version to stderr.
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        self.parse_version(&text)
            .ok_or(format!("no version in `{binary} --version` output"))
    }
}

/// llama.cpp lists the GPUs and their free memory whichever engine runs the model.
const SERVER: &str = "llama-server";
const LOAD_TIMEOUT: Duration = Duration::from_secs(600);
// ponytail: one generous deadline per task; the suite's max_tokens is the real limit.
const TASK_TIMEOUT: Duration = Duration::from_secs(3600);

pub struct Server {
    child: Child,
    url: String,
    agent: ureq::Agent,
}

impl Server {
    /// Starts the server and waits until the model is loaded.
    pub fn start(
        engine: Engine,
        model: &Path,
        context_tokens: u32,
        chat_template: Option<&str>,
    ) -> Result<Server, String> {
        let binary = engine.binary();
        // Ask the OS for a free port. Another process could take it before the
        // server binds; the health check below then fails loudly.
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| format!("no free port: {e}"))?
            .port();
        let child = Command::new(binary)
            .args(engine.args(model, port, context_tokens, chat_template)?)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start {binary} (run the CLI through `nix run`): {e}"))?;
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TASK_TIMEOUT))
            .build()
            .into();
        let mut server = Server {
            child,
            url: format!("http://127.0.0.1:{port}"),
            agent,
        };

        let deadline = Instant::now() + LOAD_TIMEOUT;
        loop {
            if let Some(status) = server.child.try_wait().map_err(|e| e.to_string())? {
                return Err(format!("{binary} exited while loading the model ({status})"));
            }
            if server
                .agent
                .get(format!("{}{}", server.url, engine.ready_path()))
                .call()
                .is_ok()
            {
                return Ok(server);
            }
            if Instant::now() > deadline {
                return Err(format!("{binary} did not load the model within {LOAD_TIMEOUT:?}"));
            }
            sleep(Duration::from_millis(250));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Completer for Server {
    fn complete(&mut self, prompt: &str, max_tokens: u32) -> Result<Completion, String> {
        let request = chat_request(prompt, max_tokens);
        let response: Value = self
            .agent
            .post(format!("{}/v1/chat/completions", self.url))
            .send_json(&request)
            .map_err(|e| e.to_string())?
            .body_mut()
            .read_json()
            .map_err(|e| e.to_string())?;
        parse_completion(&response)
    }

    fn count_tokens(&mut self, text: &str) -> Result<Option<u64>, String> {
        let sent = self
            .agent
            .post(format!("{}/tokenize", self.url))
            .send_json(tokenize_request(text));
        let response: Value = match sent {
            Err(e) if cannot_tokenize(&e) => return Ok(None),
            sent => sent
                .map_err(|e| e.to_string())?
                .body_mut()
                .read_json()
                .map_err(|e| e.to_string())?,
        };
        parse_token_count(&response).map(Some)
    }
}

/// The name the model is served and requested under.
const MODEL_NAME: &str = "speedrun";

fn chat_request(prompt: &str, max_tokens: u32) -> Value {
    json!({
        "model": MODEL_NAME,
        "messages": [{"role": "user", "content": prompt}],
        "max_tokens": max_tokens,
        "temperature": 0,
        "seed": 0,
    })
}

/// Both runtimes return the reasoning in `reasoning_content`, apart from the answer,
/// and count it in `completion_tokens`. Only gufo also says how many tokens it was.
fn parse_completion(response: &Value) -> Result<Completion, String> {
    let message = &response["choices"][0]["message"];
    let text = message["content"].as_str();
    let output_tokens = response["usage"]["completion_tokens"].as_u64();
    match (text, output_tokens) {
        (Some(text), Some(output_tokens)) => Ok(Completion {
            text: text.to_string(),
            output_tokens,
            reasoning: message["reasoning_content"].as_str().unwrap_or("").to_string(),
            reasoning_tokens: response["usage"]["completion_tokens_details"]["reasoning_tokens"].as_u64(),
        }),
        _ => Err(format!("unexpected response from the runtime: {response}")),
    }
}

/// A runtime without llama.cpp's `/tokenize` endpoint (the gufo fork, for one)
/// answers 404. That is not a failed run: the reasoning just stays uncounted.
fn cannot_tokenize(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::StatusCode(404))
}

fn tokenize_request(text: &str) -> Value {
    json!({"content": text, "add_special": false, "parse_special": true})
}

fn parse_token_count(response: &Value) -> Result<u64, String> {
    response["tokens"]
        .as_array()
        .map(|tokens| tokens.len() as u64)
        .ok_or(format!("unexpected tokenize response from the runtime: {response}"))
}

/// Raw `--list-devices` output: the GPUs the runtime can use.
pub fn list_devices() -> Result<String, String> {
    let out = Command::new(SERVER)
        .arg("--list-devices")
        .output()
        .map_err(|e| format!("could not run {SERVER} (run the CLI through `nix run`): {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_text_and_token_count_from_a_chat_completion() {
        let response = json!({
            "choices": [{"message": {"role": "assistant", "content": "ANSWER: 4"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 5},
        });
        let completion = parse_completion(&response).unwrap();
        assert_eq!((completion.text.as_str(), completion.output_tokens), ("ANSWER: 4", 5));
        assert_eq!((completion.reasoning.as_str(), completion.reasoning_tokens), ("", None));
    }

    #[test]
    fn reads_the_reasoning_returned_apart_from_the_answer() {
        // llama.cpp: the thinking in `reasoning_content`, all generated tokens in
        // `completion_tokens`, and no count of the reasoning part.
        let llama = json!({
            "choices": [{"message": {"role": "assistant", "content": "ANSWER: 4", "reasoning_content": "2+2 is 4."}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 30},
        });
        let completion = parse_completion(&llama).unwrap();
        assert_eq!(completion.text, "ANSWER: 4");
        assert_eq!(
            (completion.reasoning.as_str(), completion.reasoning_tokens),
            ("2+2 is 4.", None)
        );

        // gufo also counts the reasoning tokens, the way OpenAI does.
        let gufo = json!({
            "choices": [{"message": {"role": "assistant", "content": "ANSWER: 4", "reasoning_content": "2+2 is 4."}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 30, "completion_tokens_details": {"reasoning_tokens": 24}},
        });
        assert_eq!(parse_completion(&gufo).unwrap().reasoning_tokens, Some(24));
    }

    #[test]
    fn a_runtime_without_a_tokenize_endpoint_cannot_count() {
        assert!(cannot_tokenize(&ureq::Error::StatusCode(404)));
        assert!(!cannot_tokenize(&ureq::Error::StatusCode(500)));
        assert!(!cannot_tokenize(&ureq::Error::ConnectionFailed));
    }

    #[test]
    fn counts_tokens_from_a_tokenize_response() {
        assert_eq!(parse_token_count(&json!({"tokens": [17, 2, 9]})), Ok(3));
        assert_eq!(parse_token_count(&json!({"tokens": []})), Ok(0));
        assert!(parse_token_count(&json!({"error": "no"})).unwrap_err().contains("no"));
    }

    #[test]
    fn tokenize_requests_count_the_text_as_generated() {
        let request = tokenize_request("<think>hm");
        assert_eq!(request["content"], "<think>hm");
        // No BOS added; special-token text maps to the special token, as it did when generated.
        assert_eq!(
            (&request["add_special"], &request["parse_special"]),
            (&json!(false), &json!(true))
        );
    }

    #[test]
    fn requests_name_the_model_and_pin_sampling() {
        // gufo rejects a request without `model`; llama.cpp ignores the name.
        let request = chat_request("Hi", 7);
        assert_eq!(request["model"], MODEL_NAME);
        assert_eq!(request["messages"][0]["content"], "Hi");
        assert_eq!(
            (&request["max_tokens"], &request["temperature"], &request["seed"]),
            (&json!(7), &json!(0), &json!(0))
        );
    }

    #[test]
    fn an_error_body_is_an_error() {
        assert!(
            parse_completion(&json!({"error": {"message": "context full"}}))
                .unwrap_err()
                .contains("context full")
        );
    }

    #[test]
    fn each_engine_gets_its_own_command_line() {
        let model = Path::new("/m/x.gguf");
        let llama: Vec<_> = Engine::LlamaCpp.args(model, 4000, 8192, None).unwrap();
        assert_eq!(Engine::LlamaCpp.binary(), "llama-server");
        assert!(
            llama
                .join(" ")
                .contains("--model /m/x.gguf --host 127.0.0.1 --port 4000 --gpu-layers 999 --ctx-size 8192")
        );
        assert_eq!(Engine::Gufo.binary(), "gufo");
        assert_eq!(
            Engine::Gufo.args(model, 4000, 16384, None).unwrap().join(" "),
            "serve --host 127.0.0.1 --port 4000 --sessions 1 llm -m /m/x.gguf --served-model-name speedrun -c 16384"
        );
    }

    #[test]
    fn the_gufo_fork_differs_from_gufo_only_in_name_and_binary() {
        use clap::ValueEnum;
        let (gufo, fork) = (Engine::Gufo, Engine::GufoMikealanni);
        // The name recorded in results is exactly the `--runtime` value.
        assert_eq!(fork.name(), "gufo-mikealanni");
        assert_eq!(fork.to_possible_value().unwrap().get_name(), fork.name());
        assert_eq!(fork.binary(), "gufo-mikealanni");
        let model = Path::new("/models/m.gguf");
        assert_eq!(fork.args(model, 4000, 8192, None), gufo.args(model, 4000, 8192, None));
        assert_eq!(fork.ready_path(), gufo.ready_path());
        assert_eq!(
            fork.parse_version("gufo version 1.2 (abc)").as_deref(),
            Some("1.2 (abc)")
        );
    }

    #[test]
    fn llama_cpp_uses_the_named_built_in_chat_template() {
        let model = Path::new("/m/x.gguf");
        // With Jinja on, llama.cpp would read the name as template source.
        let args = Engine::LlamaCpp.args(model, 4000, 8192, Some("llama2")).unwrap();
        assert!(
            args.join(" ").ends_with("--no-jinja --chat-template llama2"),
            "{args:?}"
        );
        let args = Engine::LlamaCpp.args(model, 4000, 8192, None).unwrap();
        assert!(
            !args.iter().any(|a| a.contains("jinja") || a.contains("template")),
            "{args:?}"
        );
    }

    #[test]
    fn gufo_refuses_a_chat_template_it_cannot_be_given() {
        for engine in [Engine::Gufo, Engine::GufoMikealanni] {
            let err = engine
                .args(Path::new("/m/x.gguf"), 4000, 8192, Some("llama2"))
                .unwrap_err();
            assert!(err.contains("llama2"), "{err}");
        }
    }

    #[test]
    fn finds_gufo_version() {
        assert_eq!(
            Engine::Gufo
                .parse_version("gufo version development (ef79fb2-dirty)\n")
                .as_deref(),
            Some("development (ef79fb2-dirty)")
        );
        assert_eq!(
            Engine::LlamaCpp.parse_version("version: 6123 (abc1234)\n").as_deref(),
            Some("6123 (abc1234)")
        );
    }

    #[test]
    fn finds_the_version_line() {
        let output = "ggml_vulkan: Found 1 Vulkan devices\nversion: 6123 (abc1234)\nbuilt with gcc for x86_64-linux\n";
        assert_eq!(
            Engine::LlamaCpp.parse_version(output).as_deref(),
            Some("6123 (abc1234)")
        );
        assert_eq!(Engine::LlamaCpp.parse_version("nothing here"), None);
    }
}
