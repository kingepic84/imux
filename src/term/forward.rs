//! What `forward-passthrough` lets a pane send on to the outer terminal from inside a passthrough
//! envelope: a short list of sequences that change how the terminal's own window looks and that it
//! never answers. An answer would arrive on the client's input and be typed into a pane, and other
//! sequences could write files or run things, so nothing outside the list goes through.

/// Longest sequence passed on.
const MAX_FORWARD: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forward {
    /// The sequence as imux writes it to the outer terminal.
    pub bytes: Vec<u8>,
    /// It takes something away (a progress bar, a tab color, a badge): it goes out even when the
    /// pane is not on screen, so that nothing stays behind.
    pub clears: bool,
    /// It asks for the user's attention, which is limited like notifications.
    pub attention: bool,
}

fn digits(p: &[u8]) -> bool {
    p.iter().all(u8::is_ascii_digit)
}

fn base64(p: &[u8]) -> bool {
    p.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

/// The OSC with `params` (as `vte` splits it, at `;`), when it is on the list.
pub fn sequence(params: &[&[u8]]) -> Option<Forward> {
    let (mut clears, mut attention) = (false, false);
    match params {
        // progress: `OSC 9 ; 4 ; state ; percent`
        [b"9", b"4", rest @ ..] if rest.len() <= 2 && rest.iter().all(|p| digits(p)) => {
            clears = rest.first().is_some_and(|s| *s == b"0");
        }
        // tab color
        [b"6", b"1", b"bg", b"red" | b"green" | b"blue", b"brightness", n] if digits(n) => {}
        [b"6", b"1", b"bg", b"*", b"default"] => clears = true,
        [b"1337", b"SetMark"] => {}
        [b"1337", arg] => {
            if let Some(how) = arg.strip_prefix(b"RequestAttention=") {
                if !matches!(how, b"yes" | b"once" | b"no" | b"fireworks") {
                    return None;
                }
                clears = how == b"no";
                attention = !clears;
            } else if let Some(format) = arg.strip_prefix(b"SetBadgeFormat=") {
                if !base64(format) {
                    return None;
                }
                clears = format.is_empty();
            } else {
                let var = arg.strip_prefix(b"SetUserVar=")?;
                let eq = var.iter().position(|&b| b == b'=')?;
                let (name, value) = (&var[..eq], &var[eq + 1..]);
                if name.is_empty() || !name.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_') || !base64(value) {
                    return None;
                }
            }
        }
        _ => return None,
    }
    let mut bytes = b"\x1b]".to_vec();
    bytes.extend(params.join(&b';'));
    bytes.push(0x07);
    (bytes.len() <= MAX_FORWARD).then_some(Forward { bytes, clears, attention })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(body: &str) -> Option<Forward> {
        let params: Vec<&[u8]> = body.split(';').map(str::as_bytes).collect();
        sequence(&params)
    }

    #[test]
    fn the_listed_sequences_are_written_again_as_they_came() {
        for body in [
            "9;4;1;50",
            "6;1;bg;red;brightness;255",
            "1337;SetMark",
            "1337;SetBadgeFormat=aGk=",
            "1337;SetUserVar=branch=bWFpbg==",
            "1337;RequestAttention=once",
        ] {
            assert_eq!(of(body).map(|f| f.bytes), Some(format!("\x1b]{body}\x07").into_bytes()), "{body}");
        }
    }

    #[test]
    fn clearing_and_attention_are_told_apart() {
        for body in ["9;4;0", "6;1;bg;*;default", "1337;SetBadgeFormat=", "1337;RequestAttention=no"] {
            assert!(of(body).is_some_and(|f| f.clears && !f.attention), "{body}");
        }
        assert!(of("1337;RequestAttention=yes").is_some_and(|f| f.attention && !f.clears));
    }

    #[test]
    fn queries_files_and_everything_else_stay_in() {
        for body in [
            "9;4;?",
            "9;hello",
            "10;?",
            "11;?",
            "52;c;?",
            "4;1;?",
            "1337;ReportCellSize",
            "1337;ReportVariable=aGk=",
            "1337;RequestUpload=format=tgz",
            "1337;Copy=:aGk=",
            "1337;StealFocus",
            "1337;SetUserVar==aGk=",
            "1337;SetBadgeFormat=\x1b[6n",
            "50;font",
            "0;title",
        ] {
            assert_eq!(of(body), None, "{body}");
        }
        assert_eq!(of(&format!("1337;SetBadgeFormat={}", "A".repeat(2000))), None);
    }
}
