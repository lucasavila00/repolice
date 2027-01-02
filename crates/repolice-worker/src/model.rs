//! One call of the model, with the chat API that most providers have.

use std::time::Duration;

use serde_json::Value;
use tokio::time::sleep;

/// The pauses before a new try, in seconds.
const PAUSES: [u64; 6] = [2, 5, 15, 30, 60, 60];

pub struct Model {
    client: reqwest::Client,
    api: String,
    key: String,
    /// The name of the model at the provider.
    pub name: String,
}

/// Why there is no answer, also after the new tries.
#[derive(Debug)]
pub struct Failure {
    /// The status of HTTP, or the code that the API put in its answer. `None`: the API did not answer.
    pub status: Option<u16>,
    pub why: String,
}

impl Failure {
    /// If a new try can help.
    const fn is_short(&self) -> bool {
        matches!(self.status, None | Some(200 | 408 | 429 | 500..))
    }
}

impl Model {
    pub fn new(api: &str, key: &str, name: &str) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|error| error.to_string())?;
        let (api, key, name) = (api.to_owned(), key.trim().to_owned(), name.to_owned());
        Ok(Self { client, api, key, name })
    }

    /// Sends `body` until an answer comes, or no new try can help.
    pub async fn ask(&self, body: &Value) -> Result<Value, Failure> {
        let mut pauses = PAUSES.into_iter();
        loop {
            let failure = match self.send(body).await {
                Ok(answer) => return Ok(answer),
                Err(failure) => failure,
            };
            let Some(pause) = pauses.next().filter(|_| failure.is_short()) else {
                return Err(failure);
            };
            eprintln!("{} A new try in {pause} s.", failure.why);
            sleep(Duration::from_secs(pause)).await;
        }
    }

    async fn send(&self, body: &Value) -> Result<Value, Failure> {
        let lost = |error: reqwest::Error| Failure {
            status: None,
            why: format!("The model did not answer: {error}."),
        };
        let request = self.client.post(&self.api).bearer_auth(&self.key).json(body);
        let answer = request.send().await.map_err(lost)?;
        let status = answer.status().as_u16();
        let text = answer.text().await.map_err(lost)?;
        let value: Value = serde_json::from_str(&text).unwrap_or_default();
        // An error of the provider can come with the status 200.
        let choice = &value["choices"][0];
        let error = [&value["error"], &choice["error"]].into_iter().find(|error| !error.is_null());
        if status == 200 && error.is_none() && choice["message"].is_object() {
            return Ok(value);
        }
        let code = error.and_then(|error| error["code"].as_u64());
        let status = code.and_then(|code| u16::try_from(code).ok()).unwrap_or(status);
        let said: String = error.map_or(text, Value::to_string).chars().take(600).collect();
        let why = format!("The API of the model said {status}: {said}");
        Err(Failure { status: Some(status), why })
    }
}
