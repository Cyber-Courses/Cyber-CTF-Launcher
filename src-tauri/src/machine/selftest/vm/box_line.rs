//! A line of the test box's download as the setup shows it. Vagrant rewrites its progress line in
//! place (`\r`, then `ESC[K` to clear it), which a log line would show as `⌧[K`; and its rate is
//! curl's speed over the last second, often 0 on a slow mirror while the download goes on.

/// `line` without its terminal control sequences, and Vagrant's progress said plainly:
/// `Progress: 4% (Rate: 0/s, Estimated time remaining: 1:05:29)` becomes
/// `Downloading: 4%, 1:05:29 left`, its rate added only when it isn't 0.
pub(super) fn shown(line: &str) -> String {
    let plain = without_controls(line);
    let text = plain.trim();
    progress(text).unwrap_or_else(|| text.to_owned())
}

/// `line` with each CSI sequence (`ESC [ … final`) and every other control character removed.
fn without_controls(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                // Parameters and intermediates, up to the final byte (`@` to `~`).
                for f in chars.by_ref() {
                    if ('@'..='~').contains(&f) {
                        break;
                    }
                }
            }
            continue;
        }
        if !c.is_control() || c == '\t' {
            out.push(c);
        }
    }
    out
}

/// Vagrant's progress line, said plainly; None for any other line.
fn progress(text: &str) -> Option<String> {
    let rest = text.strip_prefix("Progress: ")?;
    let (percent, rest) = rest.split_once("% (Rate: ")?;
    let (rate, rest) = rest.split_once("/s, Estimated time remaining: ")?;
    let left = rest.strip_suffix(')')?.trim();
    // A value curl doesn't know yet (`--:--:--`) or that is 0 says nothing.
    let known = |v: &str| v.chars().any(|c| c.is_ascii_digit() && c != '0');
    let percent = percent.trim();
    let rate = rate.trim();
    Some(match (known(left), known(rate)) {
        (true, true) => format!("Downloading: {percent}%, {left} left ({rate}/s)"),
        (true, false) => format!("Downloading: {percent}%, {left} left"),
        (false, true) => format!("Downloading: {percent}% ({rate}/s)"),
        (false, false) => format!("Downloading: {percent}%"),
    })
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn vagrants_progress_is_said_without_its_escape_and_without_a_zero_rate() {
        // The owner's screen: `⌧[KProgress: 4% (Rate: 0/s, …)` while the box downloaded.
        assert_eq!(shown("\u{1b}[KProgress: 4% (Rate: 0/s, Estimated time remaining: 1:05:29)"), "Downloading: 4%, 1:05:29 left");
        assert_eq!(shown("\r\u{1b}[KProgress: 37% (Rate: 2389k/s, Estimated time remaining: 0:02:10)"), "Downloading: 37%, 0:02:10 left (2389k/s)");
        // Curl doesn't know the time left yet.
        assert_eq!(shown("Progress: 0% (Rate: 0/s, Estimated time remaining: --:--:--)"), "Downloading: 0%");
    }

    #[test]
    fn other_lines_lose_only_their_control_sequences() {
        assert_eq!(shown("\u{1b}[1m==> box: Adding box 'bento/debian-12'\u{1b}[0m"), "==> box: Adding box 'bento/debian-12'");
        assert_eq!(shown("Downloading bento/debian-12 for virtualbox, once…"), "Downloading bento/debian-12 for virtualbox, once…");
        // A progress line that isn't Vagrant's shape is left as it came.
        assert_eq!(shown("Progress: 12%"), "Progress: 12%");
    }
}
