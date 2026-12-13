//! One run of the Claude Code program (`claude -p`): its input, its output parsed, and the node
//! rewrite's answer.

use super::*;

/// How long `arg` is once Windows has quoted it: every quote and backslash gains a backslash at most.
#[cfg(test)]
pub(super) fn quoted_len(arg: &str) -> usize {
    arg.len() + arg.matches(['"', '\\']).count() + 2
}

/// The reply in what the program printed (`--output-format json`): its `structured_output`.
pub(super) fn parse<T: serde::de::DeserializeOwned>(printed: &str) -> Result<T, String> {
    #[derive(Deserialize)]
    struct Printed {
        structured_output: Option<serde_json::Value>,
        #[serde(default)]
        result: String,
    }
    let printed: Printed = serde_json::from_str(printed).map_err(|e| format!("Claude Code printed something the app cannot read: {e}"))?;
    let mut answer =
        printed.structured_output.ok_or_else(|| format!("The agent gave no answer the app can use: {}", printed.result.trim()))?;
    // a number past an f32's range would land as infinity and make the show unsaveable
    engine::fit_in_f32(&mut answer);
    serde_json::from_value(answer).map_err(|e| format!("The agent's answer does not fit the app: {e}"))
}

/// What the agent answers when asked to rewrite one shader node (Patch › Ask Agent…).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NodeReply {
    /// One short sentence for the editor: what changed.
    pub say: String,
    /// The node's whole new WGSL.
    pub code: String,
    /// Up to three short next requests about how the new picture looks, in plain words.
    #[serde(default)]
    pub suggestions: Vec<String>,
}

/// What the quick model answers when asked what to try on a shader node (the Ask bar's first suggestions).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NodeIdeas {
    /// Four or five short requests about how its picture looks, in plain words.
    pub suggestions: Vec<String>,
}

/// The model for the Ask bar's first suggestions: they must come in seconds, and a miss costs nothing.
const QUICK_MODEL: &str = "haiku";

/// Ask the quick model what one might change about the picture shader node `code` draws.
pub fn node_ideas(code: &str) -> Result<Vec<String>, String> {
    let schema = schemars::generate::SchemaSettings::draft07().into_generator().into_root_schema_for::<NodeIdeas>();
    let ideas: NodeIdeas =
        run(&ideas_brief(), &bare(&serde_json::to_string(&schema).expect("plain data")), &format!("CODE\n{code}"), &[], QUICK_MODEL, None)?;
    Ok(ideas.suggestions)
}

/// Run the Claude Code program on one request and wait for its reply, telling `report` how it goes.
/// `model` is File › Settings… › Model (`files::Settings::model`); `pictures` PNGs, each after a line saying what it is.
pub(super) fn ask(request: &str, pictures: &[(String, Vec<u8>)], model: &str, report: Report, stop: &Stop) -> Result<Reply, String> {
    let schema = schema();
    let system = format!("{}\n\nTHE ANSWER'S JSON SCHEMA, with what each field means\n{schema}", brief());
    run(&system, &bare(&schema), request, pictures, model, Some((report, stop)))
}

/// Stop in the pane: kills the request's program, or keeps it from starting when it has not yet. A dropped
/// answer alone left Claude Code running to its end on the person's account.
#[derive(Clone, Default)]
pub(crate) struct Stop(Arc<std::sync::Mutex<(bool, Option<engine::program::Killer>)>>);

impl Stop {
    pub(crate) fn stop(&self) {
        let mut stop = engine::lock(&self.0);
        stop.0 = true;
        if let Some(killer) = &stop.1 {
            killer.kill();
        }
    }

    /// Hands over the started program's killer; false when Stop came first.
    fn started(&self, killer: engine::program::Killer) -> bool {
        let mut stop = engine::lock(&self.0);
        stop.1 = Some(killer);
        !stop.0
    }
}

/// Ask for a new version of one shader node's code.
pub fn ask_node(code: &str, asked: &str, model: &str) -> Result<NodeReply, String> {
    let schema = schemars::generate::SchemaSettings::draft07().into_generator().into_root_schema_for::<NodeReply>();
    run(
        &node_brief(),
        &bare(&serde_json::to_string(&schema).expect("plain data")),
        &format!("CODE\n{code}\n\nREQUEST\n{asked}"),
        &[],
        model,
        None,
    )
}

fn run<T: serde::de::DeserializeOwned>(
    system: &str,
    schema: &str,
    request: &str,
    pictures: &[(String, Vec<u8>)],
    model: &str,
    report: Option<(Report, &Stop)>,
) -> Result<T, String> {
    // No tools: the agent can only answer. Safe mode keeps the person's own Claude Code setup
    // (CLAUDE.md, hooks, plugins) out of it, and nothing is saved to their session history. The
    // stream formats carry the picture in and the answer out as it is written. The system prompt
    // goes in a file: with it on the command line Windows refuses to start the program (os error
    // 206, a command line holds 32767 characters). `--json-schema` takes no file, so it gets the
    // schema without descriptions (`bare`); a test keeps that short enough.
    let brief = BriefFile::new(system).map_err(|e| format!("Could not write the agent's brief: {e}"))?;
    let mut command = engine::program::command(Program::Claude);
    command
        .args(["-p", "--safe-mode", "--tools", "", "--no-session-persistence", "--model", model])
        .arg("--system-prompt-file")
        .arg(&brief.0)
        .args(["--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
        .args(["--json-schema", schema])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    // its errors are read on a thread of their own, so a full pipe never stalls the program while
    // its output is read; the whole text is the message. Dropped on any return, it is killed and reaped
    let mut child = engine::program::Child::spawn(Program::Claude, &mut command, engine::program::Keep::All, "agent stderr")
        .map_err(|not| not.say("Could not start Claude Code"))?;
    if let Some((_, stop)) = &report
        && !stop.started(child.killer())
    {
        return Err("Stopped.".into());
    }
    let report = report.map(|(report, _)| report);
    // dropped at the end of the statement, which closes the pipe and lets the program start
    let written = child.take_stdin().expect("piped").write_all(input(request, pictures).as_bytes());
    if let Err(e) = written {
        return Err(format!("Could not reach Claude Code: {e}"));
    }
    let report = |message: Message| {
        if let Some(report) = &report {
            report(message);
        }
    };
    let (mut written, mut kb) = (0, usize::MAX);
    let mut result = None;
    for line in BufReader::new(child.take_stdout().expect("piped")).lines() {
        let Ok(line) = line else { break };
        let Ok(event) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        match (event["type"].as_str(), event["subtype"].as_str()) {
            (Some("result"), _) => result = Some(line),
            (Some("system"), Some("thinking_tokens")) => {
                let tokens = event["estimated_tokens"].as_u64().unwrap_or(0);
                report(Message::Status(format!("Thinking (about {tokens} tokens)")));
            }
            (Some("stream_event"), _) => {
                let Some(text) = event["event"]["delta"]["partial_json"].as_str() else { continue };
                written += text.len();
                if written / 1024 != kb {
                    kb = written / 1024;
                    report(Message::Status(format!("Writing the answer ({kb} kB)")));
                }
            }
            _ => {}
        }
    }
    let (status, err) = child.wait();
    let status = status.map_err(|e| format!("Claude Code did not finish: {e}"))?;
    match result {
        Some(result) if status.success() => parse(&result),
        result => {
            Err(format!("Claude Code failed: {}", if err.trim().is_empty() { result.unwrap_or_default() } else { err.trim().into() }))
        }
    }
}

/// The system prompt of one run, in the temp directory; removed when dropped, that is when the run is over.
struct BriefFile(std::path::PathBuf);

impl BriefFile {
    fn new(text: &str) -> std::io::Result<Self> {
        static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("fraktvlizer-brief-{}-{run}.txt", std::process::id()));
        std::fs::write(&path, text)?;
        Ok(Self(path))
    }
}

impl Drop for BriefFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The one message the program reads (`--input-format stream-json`): each picture after the line
/// saying what it is, then the request.
pub(super) fn input(request: &str, pictures: &[(String, Vec<u8>)]) -> String {
    let mut content = Vec::new();
    for (what, png) in pictures {
        content.push(serde_json::json!({"type": "text", "text": what}));
        content.push(serde_json::json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": base64(png)}}));
    }
    content.push(serde_json::json!({"type": "text", "text": request}));
    let message = serde_json::json!({"type": "user", "message": {"role": "user", "content": content}});
    format!("{message}\n")
}
