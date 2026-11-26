use std::time::Duration;

use serde_json::{json, Value};

pub struct Transport {
    agent: ureq::Agent,
    endpoints: Value,
}

impl Transport {
    pub fn new(endpoints: Value) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        Transport { agent, endpoints }
    }

    pub fn post(&self, url: &str, body: &Value) -> Result<Value, String> {
        let mut res = self
            .agent
            .post(url)
            .header("content-type", "application/json")
            .send(body.to_string())
            .map_err(|e| e.to_string())?;
        let status = res.status();
        let text = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
        serde_json::from_str(&text)
            .map_err(|_| format!("HTTP {status}: {}", text.chars().take(120).collect::<String>()))
    }

    fn one(&self, q: &Value) -> Value {
        let id = q["id"].clone();
        let network = q["network"].as_str().unwrap_or_default();
        let reply = match self.endpoints.get(network).and_then(Value::as_str) {
            None => Err(format!("no endpoint configured for {network}")),
            Some(base) => {
                let url = format!("{}{}", base.trim_end_matches('/'), q["path"].as_str().unwrap_or_default());
                self.post(&url, &q["body"])
            }
        };
        match reply {
            Ok(Value::Object(mut m)) => {
                m.insert("id".into(), id);
                Value::Object(m)
            }
            Ok(other) => json!({ "id": id, "error": { "message": format!("unexpected reply {other}") } }),
            Err(e) => json!({ "id": id, "error": { "message": e } }),
        }
    }

    pub fn run(&self, queries: &Value) -> Value {
        let qs = queries.as_array().cloned().unwrap_or_default();
        std::thread::scope(|s| {
            let handles: Vec<_> = qs.iter().map(|q| s.spawn(|| self.one(q))).collect();
            handles.into_iter().map(|h| h.join().expect("transport thread panicked")).collect()
        })
    }
}
