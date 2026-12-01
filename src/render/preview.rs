//! The text of the agent panel's preview, fitted to its width. Prose goes on in the rows under it.
//! A table drawn with box characters is narrowed instead, so that it keeps its shape and every
//! column shows. A cell over several lines flows anew in as many, and `…` shows where text is cut.
//! Whatever does neither (a rule, a table with more columns than fit) is cut at the edge by the
//! panel.
//!
//! Widths are counted in characters, as the panel draws them: one column each.

/// One line of a table: what is before it, its cells, and the characters that part them.
struct TableLine {
    before: String,
    left: char,
    cells: Vec<String>,
    joints: Vec<char>,
    right: char,
    /// A line between rows (`├───┼───┤`), not one with text.
    border: bool,
}

/// `line` as a line of a table, when it is one from edge to edge. Before it there may be an indent
/// and the sign an agent puts before its answer.
fn table_line(line: &str) -> Option<TableLine> {
    let chars: Vec<char> = line.trim_end().chars().collect();
    let start = chars.iter().position(|c| !matches!(c, ' ' | '\u{25cf}' | '\u{23fa}' | '\u{23bf}'))?;
    let (&left, &right) = (chars.get(start)?, chars.last()?);
    let (end, joint) = match left {
        '│' => ('│', '│'),
        '┌' => ('┐', '┬'),
        '├' => ('┤', '┼'),
        '└' => ('┘', '┴'),
        _ => return None,
    };
    if right != end || chars.len() < start + 2 {
        return None;
    }
    let inner = &chars[start + 1..chars.len() - 1];
    let border = left != '│';
    if border && !inner.iter().all(|&c| c == '─' || c == joint) {
        return None;
    }
    let cells: Vec<String> = inner.split(|&c| c == joint).map(|cell| cell.iter().collect()).collect();
    let joints = vec![joint; cells.len() - 1];
    Some(TableLine { before: chars[..start].iter().collect(), left, cells, joints, right, border })
}

/// `text` in exactly `width` columns: filled with spaces, or cut with `…` as the last one.
fn fitted(text: &str, width: usize) -> String {
    let length = text.chars().count();
    if length <= width {
        return format!("{text}{}", " ".repeat(width - length));
    }
    let kept: String = text.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}\u{2026}")
}

/// Whether the table shows that it draws a border between its rows: more than the one that may
/// only part its heading from them.
fn parts_its_rows(table: &[TableLine]) -> bool {
    table.iter().filter(|line| line.left == '├').count() > 1
}

/// Whether `lines`, which follow one another between two borders, can be one row whose cells were
/// wrapped: wherever a cell goes on, the word it goes on with did not fit on the line before. Rows
/// that happen to fill their columns pass too, so the table must part its rows as well.
fn one_row(lines: &[TableLine]) -> bool {
    lines.windows(2).all(|pair| {
        pair[0].cells.iter().zip(&pair[1].cells).all(|(above, below)| {
            let (text, next) = (above.trim(), below.split_whitespace().next());
            next.is_none_or(|word| !text.is_empty() && text.chars().count() + 1 + word.chars().count() > above.chars().count().saturating_sub(2))
        })
    })
}

/// `text` over `count` lines of `width` columns, broken at spaces where it can be; what does not
/// fit is cut off the last one.
fn flowed(text: &str, width: usize, count: usize) -> Vec<String> {
    let mut rest: Vec<char> = text.chars().collect();
    let mut lines = Vec::with_capacity(count);
    for line in 0..count {
        if line + 1 == count || rest.len() <= width {
            lines.push(fitted(&rest.iter().collect::<String>(), width));
            rest.clear();
            continue;
        }
        let cut = rest[..=width].iter().rposition(|c| *c == ' ').filter(|&at| at > 0).unwrap_or(width);
        let kept: String = rest[..cut].iter().collect();
        lines.push(fitted(kept.trim_end(), width));
        let spaces = rest[cut..].iter().take_while(|c| **c == ' ').count();
        rest.drain(..cut + spaces);
    }
    lines
}

/// The lines of a table, all with as many cells, in at most `width` columns; `None` when not even
/// one character of every column fits. Narrow columns keep their width, and the wide ones share
/// what is left evenly.
fn narrowed(table: &[TableLine], width: usize) -> Option<Vec<String>> {
    let columns = table.first()?.cells.len();
    let before = table.iter().map(|l| l.before.chars().count()).max().unwrap_or(0);
    // the edges and joints, and a space on both sides of every cell
    let room = width.checked_sub(before + columns + 1 + 2 * columns).filter(|room| *room >= columns)?;
    let natural: Vec<usize> = (0..columns)
        .map(|c| table.iter().filter(|l| !l.border).map(|l| l.cells[c].trim().chars().count()).max().unwrap_or(0).max(1))
        .collect();
    let mut order: Vec<usize> = (0..columns).collect();
    order.sort_by_key(|&c| natural[c]);
    let (mut widths, mut left) = (vec![0; columns], room);
    for (done, &c) in order.iter().enumerate() {
        widths[c] = natural[c].min(left / (columns - done));
        left -= widths[c];
    }
    let drawn = |line: &TableLine, cells: Vec<String>| {
        let mut row = format!("{}{}", line.before, line.left);
        row.push_str(&cells.join(&line.joints.first().map_or_else(String::new, char::to_string)));
        row.push(line.right);
        row
    };
    let mut rows = Vec::with_capacity(table.len());
    // a border, or the lines of text between two
    for part in table.chunk_by(|a, b| !a.border && !b.border) {
        if part[0].border {
            rows.push(drawn(&part[0], widths.iter().map(|w| "─".repeat(w + 2)).collect()));
            continue;
        }
        let whole = parts_its_rows(table) && one_row(part);
        let columns: Vec<Vec<String>> = (0..columns)
            .map(|c| {
                let texts = part.iter().map(|line| line.cells[c].trim());
                if whole {
                    let text = texts.filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
                    flowed(&text, widths[c], part.len())
                } else {
                    texts.map(|t| fitted(t, widths[c])).collect()
                }
            })
            .collect();
        rows.extend(part.iter().enumerate().map(|(at, line)| drawn(line, columns.iter().map(|cell| format!(" {} ", cell[at])).collect())));
    }
    Some(rows)
}

/// A line of prose as the rows it takes in `width` columns: broken at a space where there is one in
/// the second half of the row, with the line's indent on the rows after the first. A line of box
/// drawing alone (a rule) is left to be cut: its rest says nothing.
fn wrapped(line: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    if width == 0 || chars.len() <= width || chars.iter().all(|c| *c == ' ' || ('\u{2500}'..='\u{257f}').contains(c)) {
        return vec![line.to_string()];
    }
    let indent = Some(chars.iter().take_while(|c| **c == ' ').count()).filter(|n| *n < width / 2).unwrap_or(0);
    let mut rows: Vec<String> = Vec::new();
    let mut rest = chars.as_slice();
    while !rest.is_empty() {
        let lead = if rows.is_empty() { 0 } else { indent };
        let room = width - lead;
        let cut = if rest.len() <= room {
            rest.len()
        } else {
            rest[..=room].iter().rposition(|c| *c == ' ').filter(|&at| at > room / 2).unwrap_or(room)
        };
        let text: String = rest[..cut].iter().collect();
        rows.push(format!("{}{}", " ".repeat(lead), text.trim_end()));
        rest = &rest[cut..];
        let spaces = rest.iter().take_while(|c| **c == ' ').count();
        rest = &rest[spaces..];
    }
    rows
}

/// The rows that show `lines` in a preview `width` columns wide.
pub fn rows(lines: &[String], width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let Some(first) = table_line(&lines[at]) else {
            out.extend(wrapped(&lines[at], width));
            at += 1;
            continue;
        };
        let columns = first.cells.len();
        let mut table = vec![first];
        table.extend(lines[at + 1..].iter().map_while(|line| table_line(line).filter(|l| l.cells.len() == columns)));
        let own = &lines[at..at + table.len()];
        at += table.len();
        let fits = own.iter().all(|line| line.chars().count() <= width);
        match narrowed(&table, width).filter(|_| !fits) {
            Some(narrow) => out.extend(narrow),
            None => out.extend(own.iter().cloned()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|s| s.to_string()).collect()
    }

    const TABLE: [&str; 5] = [
        "  ┌───────────────────────────────┬──────┬─────────────────────────────────────────┐",
        "  │ What you brought up           │ Item │ Status                                  │",
        "  ├───────────────────────────────┼──────┼─────────────────────────────────────────┤",
        "  │ First slash command after the │ 3    │ Not reproduced. It ran as a command.    │",
        "  └───────────────────────────────┴──────┴─────────────────────────────────────────┘",
    ];

    #[test]
    fn a_wide_table_is_narrowed_with_every_column_and_its_shape_kept() {
        assert_eq!(
            rows(&lines(&TABLE), 44),
            [
                "  ┌────────────────┬──────┬────────────────┐",
                "  │ What you brou… │ Item │ Status         │",
                "  ├────────────────┼──────┼────────────────┤",
                "  │ First slash c… │ 3    │ Not reproduce… │",
                "  └────────────────┴──────┴────────────────┘",
            ]
        );
        for width in 0..100 {
            let got = rows(&lines(&TABLE), width);
            assert_eq!(got.len(), TABLE.len(), "{width}: no line is added or lost");
            // two spaces, four edges, a space beside each of three cells, and one character in each
            if width >= 2 + 4 + 6 + 3 {
                let long = got.iter().map(|r| r.chars().count()).max().unwrap();
                assert!(long <= width, "{width}: {got:?}");
                assert!(got.iter().all(|r| r.chars().count() == long), "{width}: the edges line up: {got:?}");
            } else {
                assert_eq!(got, TABLE, "{width}: too narrow for every column: left to be cut");
            }
        }
    }

    #[test]
    fn a_table_that_fits_stays_as_it_is_and_part_of_one_is_narrowed_too() {
        assert_eq!(rows(&lines(&TABLE), 200), TABLE);
        let end = rows(&lines(&TABLE[3..]), 30);
        assert_eq!(end.len(), 2);
        assert!(end[0].starts_with("  │ First") && end[0].ends_with('│') && end[0].chars().count() <= 30, "{end:?}");
        let answer = rows(&lines(&["\u{25cf} │ a very long first cell here │ b │"]), 20);
        assert!(answer[0].starts_with("\u{25cf} │ a very") && answer[0].ends_with("\u{2026} │ b │"), "{answer:?}");
    }

    #[test]
    fn a_cell_over_several_lines_flows_anew_in_as_many() {
        let table = lines(&[
            "│ Item                │ Status                              │",
            "├─────────────────────┼─────────────────────────────────────┤",
            "│ First slash command │ Not reproduced. In three trials, an │",
            "│ after the dialog    │ immediate rename ran as a command.  │",
            "├─────────────────────┼─────────────────────────────────────┤",
            "│ Emulator            │ Answered.                           │",
            "└─────────────────────┴─────────────────────────────────────┘",
        ]);
        assert_eq!(
            rows(&table, 45),
            [
                "│ Item                │ Status              │",
                "├─────────────────────┼─────────────────────┤",
                "│ First slash command │ Not reproduced. In  │",
                "│ after the dialog    │ three trials, an i… │",
                "├─────────────────────┼─────────────────────┤",
                "│ Emulator            │ Answered.           │",
                "└─────────────────────┴─────────────────────┘",
            ]
        );
        let narrow = rows(&table, 30);
        assert!(narrow[2].contains("│ First slash") && narrow[3].contains("│ command") && narrow[3].contains('\u{2026}'), "no word goes missing before the cut: {narrow:?}");
    }

    #[test]
    fn rows_that_no_border_parts_are_not_run_together() {
        let table = lines(&[
            "│ name   │ what it is for, at some length here │",
            "├────────┼─────────────────────────────────────┤",
            "│ apple  │ the first of them, in the first row │",
            "│ banana │ the second, in a row of its own     │",
            "└────────┴─────────────────────────────────────┘",
        ]);
        let got = rows(&table, 30);
        assert!(got[2].starts_with("│ apple  │ the first") && got[3].starts_with("│ banana │ the second"), "{got:?}");
        assert_eq!(flowed("one two three four", 9, 2), ["one two  ", "three fo\u{2026}"]);
        assert_eq!(flowed("abcdefghij", 4, 3), ["abcd", "efgh", "ij  "]);
        assert_eq!(flowed("short", 8, 2), ["short   ", "        "]);
    }

    #[test]
    fn tables_of_other_shapes_do_not_share_widths_and_prose_is_no_table() {
        let two = rows(&lines(&["│ one cell that is long enough to cut │", "│ a │ second table that is also long │"]), 20);
        assert_eq!(two, ["│ one cell that i… │", "│ a │ second tabl… │"]);
        let prose = rows(&lines(&["│ a line that starts like a table and goes on"]), 20);
        assert!(prose.len() > 1, "{prose:?}");
    }

    #[test]
    fn a_wide_line_of_prose_goes_on_in_the_next_row_and_nothing_of_it_is_lost() {
        assert_eq!(wrapped("short", 20), ["short"]);
        assert_eq!(wrapped("  an immediate rename ran as a command each time", 20), ["  an immediate", "  rename ran as a", "  command each time"]);
        assert_eq!(wrapped("abcdefghij", 4), ["abcd", "efgh", "ij"], "a word longer than the row is broken");
        assert_eq!(wrapped("\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}", 4).len(), 1, "a rule is cut, not carried on");
        assert_eq!(wrapped("    indented line goes on", 14), ["    indented", "    line goes", "    on"]);
        for width in 1..30 {
            let line = "  A terminal emulator: answered above. Recording is still to do.";
            let got = wrapped(line, width);
            assert!(got.iter().all(|r| r.chars().count() <= width), "{width}: {got:?}");
            let words = |s: &str| s.split_whitespace().collect::<String>();
            assert_eq!(words(&got.concat()), words(line), "{width}");
        }
    }
}
