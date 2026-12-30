//! Optional, read-only Twitch chat for audience voting and sound triggers.
//! Nothing connects until the user asks, and no account or password is used.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub user: String,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChatState {
    Connecting,
    Connected,
    Failed,
}

pub struct Chat {
    rx: Receiver<Message>,
    stop: Arc<AtomicBool>,
    state: Arc<AtomicU8>,
}

/// Clean up a channel name or URL. `None` if it can't be a Twitch name.
pub fn channel_name(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('/');
    let s = s.rsplit('/').next()?.trim_start_matches(['#', '@']).to_ascii_lowercase();
    (!s.is_empty() && s.len() <= 25 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then_some(s)
}

/// Parse `:user!user@host PRIVMSG #channel :text`.
pub fn parse_line(line: &str) -> Option<Message> {
    let line = line.trim_end();
    let line = if line.starts_with('@') { line.split_once(' ')?.1 } else { line };
    let (who, rest) = line.strip_prefix(':')?.split_once(' ')?;
    let rest = rest.strip_prefix("PRIVMSG ")?;
    let text = rest.split_once(" :")?.1;
    let user = who.split('!').next()?.to_ascii_lowercase();
    Some(Message { user, text: text.chars().take(300).collect() })
}

impl Chat {
    pub fn connect(channel: &str) -> Option<Chat> {
        let channel = channel_name(channel)?;
        let (tx, rx) = sync_channel(500);
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(AtomicU8::new(0));
        let (flag, st) = (stop.clone(), state.clone());
        std::thread::Builder::new()
            .name("chat".into())
            .spawn(move || {
                let run = || -> std::io::Result<()> {
                    let addr = ("irc.chat.twitch.tv", 6667).to_socket_addrs()?.next().ok_or(ErrorKind::NotFound)?;
                    let mut sock = TcpStream::connect_timeout(&addr, Duration::from_secs(8))?;
                    sock.set_read_timeout(Some(Duration::from_millis(500)))?;
                    let nick = 10000 + std::process::id() % 80000;
                    write!(sock, "PASS SCHMOOPIIE\r\nNICK justinfan{nick}\r\nJOIN #{channel}\r\n")?;
                    let mut reader = BufReader::new(sock.try_clone()?);
                    let mut line = Vec::new();
                    let opened = std::time::Instant::now();
                    while !flag.load(Ordering::Relaxed) {
                        if st.load(Ordering::Relaxed) == 0 && opened.elapsed() > Duration::from_secs(12) {
                            return Err(ErrorKind::TimedOut.into());
                        }
                        match reader.read_until(b'\n', &mut line) {
                            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                            Ok(_) => {}
                            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
                            Err(e) => return Err(e),
                        }
                        let text = String::from_utf8_lossy(&line).into_owned();
                        line.clear();
                        if let Some(rest) = text.strip_prefix("PING") {
                            write!(sock, "PONG{rest}")?;
                        } else if text.contains(" 366 ") || text.contains(" ROOMSTATE ") {
                            st.store(1, Ordering::Relaxed);
                        } else if let Some(m) = parse_line(&text) {
                            let _ = tx.try_send(m);
                        }
                    }
                    Ok(())
                };
                if run().is_err() {
                    st.store(2, Ordering::Relaxed);
                }
            })
            .ok()?;
        Some(Chat { rx, stop, state })
    }
    /// A connected chat that receives nothing, for tests that call `Game::hear` directly.
    pub fn simulated() -> Chat {
        let (_, rx) = sync_channel(1);
        Chat { rx, stop: Arc::default(), state: Arc::new(AtomicU8::new(1)) }
    }
    pub fn state(&self) -> ChatState {
        match self.state.load(Ordering::Relaxed) {
            0 => ChatState::Connecting,
            1 => ChatState::Connected,
            _ => ChatState::Failed,
        }
    }
    pub fn poll(&self) -> Vec<Message> {
        self.rx.try_iter().collect()
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// One round of audience voting. Each viewer gets one vote and may change it.
#[derive(Clone, Debug, Default)]
pub struct Ballot {
    pub votes: HashMap<String, u32>,
    pub opened: f64,
    pub last: f64,
}

/// Read a vote: a pass or fail keyword, or a number from 0 to 5.
pub fn parse_vote(text: &str, scored: bool, pass: &[String], fail: &[String]) -> Option<u32> {
    let t = text.trim().to_lowercase();
    if scored {
        return t.parse::<u32>().ok().filter(|v| *v <= 5);
    }
    let hit = |list: &[String]| list.iter().any(|k| k.to_lowercase() == t);
    if hit(pass) {
        Some(5)
    } else if hit(fail) {
        Some(0)
    } else {
        None
    }
}

impl Ballot {
    pub fn new(now: f64) -> Self {
        Self { votes: HashMap::new(), opened: now, last: now }
    }
    pub fn cast(&mut self, user: &str, v: u32, now: f64) {
        self.votes.insert(user.to_string(), v.min(5));
        self.last = now;
    }
    /// Average vote from 0 to 5.
    pub fn average(&self) -> Option<f32> {
        (!self.votes.is_empty()).then(|| self.votes.values().sum::<u32>() as f32 / self.votes.len() as f32)
    }
    /// Whether voting is over. Zero disables a limit.
    pub fn closed(&self, now: f64, limit: f64, max_votes: usize, idle: f64) -> bool {
        now - self.opened >= limit
            || (max_votes > 0 && self.votes.len() >= max_votes)
            || (idle > 0.0 && !self.votes.is_empty() && now - self.last >= idle)
    }
}

/// A command typed in chat.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// `!pack <link>` offers a pack to the streamer.
    Pack(String),
    /// `!pick <n>` chooses one of the offered clips.
    Pick(usize),
}

pub fn parse_command(text: &str) -> Option<Command> {
    let mut w = text.split_whitespace();
    let (cmd, arg) = (w.next()?.to_lowercase(), w.next()?);
    match cmd.as_str() {
        "!pack" | "!submit" => Some(Command::Pack(arg.to_string())),
        "!pick" | "!choose" => arg.parse::<usize>().ok().filter(|n| (1..=9).contains(n)).map(|n| Command::Pick(n - 1)),
        _ => None,
    }
}
