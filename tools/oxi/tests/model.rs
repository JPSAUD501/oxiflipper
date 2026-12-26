// SPDX-License-Identifier: GPL-3.0-only

//! `oxi mcp` as the program of an agent starts it, with the client of the official SDK at the other end.

mod common;

use std::{process::Stdio, thread};

use common::{Bench, LONG};
use oxiflipper_client::{Device, Done, Keys, Wait, oxi::problem::Code};
use oxiflipper_design::Key;
use oxiflipper_oxi::simulate::{Act, Notice};
use rmcp::{
    ClientHandler, RoleClient, ServiceExt,
    model::{
        CallToolRequest, CallToolRequestParams, CallToolResult, ClientRequest, ProgressNotificationParam, ServerResult,
    },
    service::{NotificationContext, PeerRequestOptions, RequestHandle, RunningService},
};
use serde_json::{Value, json};
use tokio::{
    process::{Child, Command},
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
    task::block_in_place,
    time::timeout,
};

struct Agent {
    program: RunningService<RoleClient, Hears>,
    progress: UnboundedReceiver<ProgressNotificationParam>,
    /// It ends with this.
    _child: Child,
}

struct Hears(UnboundedSender<ProgressNotificationParam>);

impl ClientHandler for Hears {
    async fn on_progress(&self, progress: ProgressNotificationParam, _: NotificationContext<RoleClient>) {
        let _ = self.0.send(progress);
    }
}

impl Agent {
    async fn new(bench: &Bench) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_oxi"))
            .args(["--device", &bench.flipper.address().to_string(), "mcp", "--planned"])
            .env("OXI_HOME", &bench.home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("it runs");
        let (from, to) = (child.stdout.take().expect("its output"), child.stdin.take().expect("its input"));
        let (hears, progress) = mpsc::unbounded_channel();
        let program = Hears(hears).serve((from, to)).await.expect("both know the protocol");
        Self { program, progress, _child: child }
    }

    async fn start(&self, tool: &'static str, arguments: Value) -> RequestHandle<RoleClient> {
        let arguments = arguments.as_object().cloned().unwrap_or_default();
        let asked = CallToolRequest::new(CallToolRequestParams::new(tool).with_arguments(arguments));
        let asked = ClientRequest::CallToolRequest(asked);
        self.program.send_cancellable_request(asked, PeerRequestOptions::no_options()).await.expect("it is sent")
    }

    async fn call(&self, tool: &'static str, arguments: Value) -> CallToolResult {
        result(self.start(tool, arguments).await).await
    }
}

async fn result(asked: RequestHandle<RoleClient>) -> CallToolResult {
    match timeout(LONG, asked.await_response()).await.expect("it answers").expect("it is no error of the protocol") {
        ServerResult::CallToolResult(result) => result,
        other => panic!("{other:?}"),
    }
}

fn words(result: &CallToolResult) -> String {
    result.content.iter().filter_map(|part| part.as_text()).map(|part| part.text.as_str()).collect()
}

fn started(notice: &Notice) -> bool {
    matches!(notice, Notice::Started { .. })
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_nobody_paired_is_told_who_can_change_that() {
    let bench = Bench::new("model-pairing", false);
    let agent = Agent::new(&bench).await;
    let read = json!({ "operation": "read", "path": "/ext/infrared/Television.ir" });
    let refused = agent.call("files_read", read.clone()).await;
    assert_eq!(refused.is_error, Some(true));
    assert!(words(&refused).contains("oxi pair"), "{}", words(&refused));

    // The person does it in a terminal, while the agent is still there.
    block_in_place(|| bench.answer(&bench.device(), Act::Yes)).expect("they said yes");
    let read = agent.call("files_read", read).await;
    let said = read.structured_content.expect("it reads now");
    assert!(said["text"].as_str().is_some_and(|text| text.starts_with("Filetype: IR signals file")), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_sees_the_display_as_an_image() {
    let (bench, _) = Bench::paired("model-display", false);
    let agent = Agent::new(&bench).await;
    let looked = agent.call("look", json!({ "operation": "image" })).await;
    let image = looked.content.iter().find_map(|part| part.as_image()).expect("an image");
    let file = data_encoding::BASE64.decode(image.data.as_bytes()).expect("base64");
    let picture = png::Decoder::new(std::io::Cursor::new(file)).read_info().expect("a PNG").info().size();
    assert_eq!(picture, (128 * 6, 64 * 6));
    assert!(
        looked.structured_content.is_some_and(|said| said.get("picture").is_none()),
        "not a second time, as letters"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_makes_a_theme_and_sees_it_without_a_flipper() {
    let bench = Bench::new("model-theme", false);
    let folder = bench.home.join("Rain");
    let icons = folder.join("Icons/Archive");
    std::fs::create_dir_all(&icons).expect("there is room");
    std::fs::write(icons.join("dir_10px.bmx"), [8, 0, 0, 0, 1, 0, 0, 0, 0, 0x81]).expect("there is room");
    let agent = Agent::new(&bench).await;
    let checked = agent.call("theme_check", json!({ "folder": folder, "preview": true })).await;
    assert!(checked.content.iter().any(|part| part.as_image().is_some()), "{checked:?}");
    let packed = agent.call("theme_pack", json!({ "folder": folder })).await;
    let said = packed.structured_content.expect("it was made");
    let made = said["themes"][0]["saved"].as_str().expect("it says where").to_owned();
    std::fs::write(format!("{made}/mine.txt"), "mine").expect("there is room");
    assert_eq!(agent.call("theme_pack", json!({ "folder": folder })).await.is_error, Some(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_hears_how_far_it_is_and_what_came_of_it() {
    let (bench, _) = Bench::paired("model-progress", true);
    let mut agent = Agent::new(&bench).await;
    let asked = agent.start("listen", json!({ "operation": "tag.read" })).await;
    block_in_place(|| bench.sees(started));
    bench.flipper.pass(500);
    let first = timeout(LONG, agent.progress.recv()).await.expect("it says so").expect("it is there");
    assert_eq!((first.progress, first.total), (5.0, Some(16.0)));
    bench.flipper.pass(2_000);
    let read = result(asked).await.structured_content.expect("it found a tag");
    assert_eq!((&read["state"], &read["found"]["tag_read"]["id"]), (&json!("DONE"), &json!("04A1B2C3")), "{read}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_was_stopped_is_told_not_to_try_again() {
    let (bench, _) = Bench::paired("model-back", true);
    let agent = Agent::new(&bench).await;
    let asked = agent.start("listen", json!({ "operation": "tag.read" })).await;
    block_in_place(|| bench.sees(started));
    bench.flipper.act(Act::Press(Key::Back));
    let write = json!({ "operation": "write", "path": "/ext/a.txt", "text": "a" });
    for stopped in [result(asked).await, agent.call("files_write", write).await] {
        assert_eq!(stopped.is_error, Some(true));
        assert!(words(&stopped).contains("Do not try again"), "{}", words(&stopped));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_waits_for_another_one_is_not_told_to_stop() {
    let (bench, _) = Bench::paired("model-other", true);
    let other = Device::new(bench.flipper.address(), Keys::at(bench.home.join("beta")));
    block_in_place(|| bench.answer_as("beta", &other, Act::Yes)).expect("the person said yes");
    let agent = Agent::new(&bench).await;
    let reads = thread::spawn(move || other.run("tag.read", json!({}), &mut Wait::at_most(LONG)));
    block_in_place(|| bench.sees(started));
    let waits = agent.start("wait", json!({ "job": 1 })).await;
    bench.flipper.act(Act::Press(Key::Back));
    let waited = words(&result(waits).await);
    assert!(waited.contains("beta") && !waited.contains("Do not try again"), "{waited}");
    let write = json!({ "operation": "write", "path": "/ext/a.txt", "text": "a" });
    assert_eq!(agent.call("files_write", write).await.is_error, Some(false));

    let Ok(Done::Job(read)) = reads.join().expect("it does not panic") else { panic!("it is a job") };
    assert_eq!(read.problem.expect("it says why").code(), Code::StoppedByPerson);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_that_is_cancelled_stops_what_it_started() {
    let (bench, _) = Bench::paired("model-cancel", true);
    let agent = Agent::new(&bench).await;
    let asked = agent.start("listen", json!({ "operation": "tag.read" })).await;
    block_in_place(|| bench.sees(started));
    asked.cancel(None).await.expect("it is sent");
    block_in_place(|| bench.sees(|notice| matches!(notice, Notice::Ended { .. })));
}
