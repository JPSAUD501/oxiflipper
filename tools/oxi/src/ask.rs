// SPDX-License-Identifier: GPL-3.0-only

//! What a command that does several things in a row needs: what each one found, and words that say what to do when one
//! goes wrong.

use std::{io, path::Path};

use oxiflipper_client::{
    Device, Done, Error, Problem, Wait,
    oxi::{Job, job::State, problem::Code, problem::Retry},
};
use serde_json::Value;

/// Does an operation to its end, and gives what it found. A job that went wrong is an error like any other.
pub fn found(device: &Device, operation: &str, arguments: Value) -> Result<Value, Error> {
    match device.run(operation, arguments, &mut Wait::for_the_end())? {
        Done::Job(job) => match problem(&job) {
            Some(problem) => Err(problem.into()),
            None => Ok(found_by(&job)),
        },
        done => Ok(done.into_json()),
    }
}

/// What a job gave, without the name of its operation around it.
pub fn found_by(job: &Job) -> Value {
    let said = oxiflipper_client::job(job);
    said["found"].as_object().and_then(|found| found.values().next()).cloned().unwrap_or_default()
}

/// Why a job did not come to a good end.
pub fn problem(job: &Job) -> Option<Problem> {
    if !matches!(job.state(), State::Stopped | State::Failed) {
        return None;
    }
    let told = job.problem.map(Problem::from).filter(|problem| problem.code != Code::None);
    let unknown = Problem { code: Code::Failed, retry: Retry::Later, job: 0, again_after_ms: 0, detail: None };
    Some(told.unwrap_or(unknown))
}

/// The same error with words for this very moment. The code alone knows nothing of what was going on.
pub fn advised(error: Error, advice: &[(Code, &'static str)]) -> Error {
    let Error::Problem(problem) = error else { return error };
    let words = advice.iter().find(|(code, _)| *code == problem.code).map(|(_, words)| *words);
    Problem { detail: words.or(problem.detail), ..problem }.into()
}

/// Something of this computer that is not as it has to be. The words go after the path, and end without a point.
pub fn here(path: &Path, why: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Error {
    Error::Here { path: path.into(), why: io::Error::other(why) }
}
