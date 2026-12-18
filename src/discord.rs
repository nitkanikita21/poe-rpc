//! З'єднання з Discord: перепідключення, ліміт частоти, дедуплікація.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use discord_rich_presence::activity::Activity;
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};

/// Discord пропускає не більше 5 оновлень статусу за 20 секунд.
const RATE_WINDOW: Duration = Duration::from_secs(20);
const RATE_MAX: usize = 5;
const RETRY_EVERY: Duration = Duration::from_secs(10);

pub struct Discord {
    client_id: String,
    client: Option<DiscordIpcClient>,
    /// Що зараз показано (JSON), щоб не слати те саме повторно.
    shown: Option<String>,
    sent: VecDeque<Instant>,
    next_connect: Instant,
}

pub enum Outcome {
    /// Статус актуальний.
    Done,
    /// Треба повторити не раніше ніж о вказаний час (ліміт або Discord недоступний).
    RetryAt(Instant),
}

impl Discord {
    pub fn new(client_id: String) -> Self {
        Self { client_id, client: None, shown: None, sent: VecDeque::new(), next_connect: Instant::now() }
    }

    /// Показує `activity` (або прибирає статус, якщо `None`).
    pub fn show(&mut self, activity: Option<&Activity<'static>>) -> Outcome {
        let payload = activity.map(|a| serde_json::to_string(a).unwrap_or_default());
        if payload == self.shown && (self.client.is_some() || payload.is_none()) {
            return Outcome::Done;
        }
        let Some(activity) = activity else {
            // Гра закрита: закриваємо з'єднання — Discord прибере статус сам.
            self.disconnect();
            self.shown = None;
            return Outcome::Done;
        };

        let now = Instant::now();
        while self.sent.front().is_some_and(|t| now.duration_since(*t) >= RATE_WINDOW) {
            self.sent.pop_front();
        }
        if self.sent.len() >= RATE_MAX {
            return Outcome::RetryAt(self.sent[0] + RATE_WINDOW);
        }

        let Some(client) = self.connect() else { return Outcome::RetryAt(self.next_connect) };
        let result = client.set_activity(activity.clone()).and_then(|()| client.recv());
        match result {
            Ok((_, reply)) => {
                self.sent.push_back(now);
                if reply.get("evt").and_then(|e| e.as_str()) == Some("ERROR") {
                    let msg = reply.pointer("/data/message").and_then(|m| m.as_str()).unwrap_or("?");
                    eprintln!("[discord] відхилив статус: {msg}");
                }
                self.shown = payload;
                Outcome::Done
            }
            Err(e) => {
                eprintln!("[discord] зв'язок втрачено ({e}), перепідключусь");
                self.disconnect();
                self.next_connect = now + Duration::from_secs(2);
                Outcome::RetryAt(self.next_connect)
            }
        }
    }

    fn connect(&mut self) -> Option<&mut DiscordIpcClient> {
        if self.client.is_none() {
            if Instant::now() < self.next_connect {
                return None;
            }
            let mut c = DiscordIpcClient::new(&self.client_id);
            match c.connect() {
                Ok(()) => {
                    eprintln!("[discord] підключено");
                    self.client = Some(c);
                    self.shown = None;
                }
                Err(_) => {
                    self.next_connect = Instant::now() + RETRY_EVERY;
                    return None;
                }
            }
        }
        self.client.as_mut()
    }

    pub fn disconnect(&mut self) {
        if let Some(mut c) = self.client.take() {
            let _ = c.clear_activity().and_then(|()| c.recv().map(|_| ()));
            let _ = c.close();
            eprintln!("[discord] статус прибрано");
        }
    }
}
