use serde::Serialize;

const EVENT_START: &str = "<log4j:Event";
const EVENT_END: &str = "</log4j:Event>";

#[derive(Clone, Debug, Serialize)]
pub struct LogLine {
    pub level: String,
    pub thread: String,
    pub text: String,
}

#[derive(Default)]
pub struct LogParser {
    buf: Option<String>,
}

impl LogParser {
    pub fn feed(&mut self, line: &str, stderr: bool) -> Option<LogLine> {
        if let Some(buf) = self.buf.as_mut() {
            buf.push('\n');
            buf.push_str(line);
            if !line.contains(EVENT_END) {
                return None;
            }

            let event = self.buf.take().unwrap_or_default();

            return Some(parse_event(&event));
        }

        if !line.trim_start().starts_with(EVENT_START) {
            return Some(plain(line, stderr));
        }

        if line.contains(EVENT_END) {
            return Some(parse_event(line));
        }

        self.buf = Some(line.to_string());

        None
    }
}

fn attr<'a>(src: &'a str, name: &str) -> &'a str {
    let key = format!("{name}=\"");
    let start = match src.find(&key) {
        Some(i) => i + key.len(),
        None => return "",
    };

    src[start..].split('"').next().unwrap_or("")
}

fn cdata(src: &str) -> Option<&str> {
    let start = src.find("<![CDATA[")? + 9;
    let len = src[start..].find("]]>")?;

    Some(&src[start..start + len])
}

fn parse_event(ev: &str) -> LogLine {
    let mut text = cdata(ev).unwrap_or("").trim_end().to_string();
    let throwable = ev.find("<log4j:Throwable>").and_then(|i| cdata(&ev[i..]));
    if let Some(t) = throwable {
        text.push('\n');
        text.push_str(t.trim_end());
    }

    LogLine {
        level: attr(ev, "level").to_string(),
        thread: attr(ev, "thread").to_string(),
        text,
    }
}

fn plain(line: &str, stderr: bool) -> LogLine {
    let upper = line.to_ascii_uppercase();
    let mut level = "INFO";
    if stderr || upper.contains("WARN") {
        level = "WARN";
    }

    if upper.contains("ERROR") || upper.contains("EXCEPTION") {
        level = "ERROR";
    }

    LogLine {
        level: level.to_string(),
        thread: String::new(),
        text: line.to_string(),
    }
}
