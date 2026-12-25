//! Small line-level diff used by the history viewer.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
}

const MAX_LCS_CELLS: usize = 4_000_000;

/// Compare `old` and `new` line by line. Very large pairs fall back to a plain
/// remove-all/add-all listing to keep memory bounded.
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let n = a.len();
    let m = b.len();

    if n.saturating_mul(m) > MAX_LCS_CELLS {
        let mut out = Vec::with_capacity(n + m);
        out.extend(a.iter().map(|s| DiffLine { kind: DiffKind::Removed, text: (*s).to_string() }));
        out.extend(b.iter().map(|s| DiffLine { kind: DiffKind::Added, text: (*s).to_string() }));
        return out;
    }

    let width = m + 1;
    let mut lcs = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i * width + j] = if a[i] == b[j] {
                lcs[(i + 1) * width + j + 1] + 1
            } else {
                lcs[(i + 1) * width + j].max(lcs[i * width + j + 1])
            };
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffLine { kind: DiffKind::Same, text: a[i].to_string() });
            i += 1;
            j += 1;
        } else if lcs[(i + 1) * width + j] >= lcs[i * width + j + 1] {
            out.push(DiffLine { kind: DiffKind::Removed, text: a[i].to_string() });
            i += 1;
        } else {
            out.push(DiffLine { kind: DiffKind::Added, text: b[j].to_string() });
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine { kind: DiffKind::Removed, text: a[i].to_string() });
        i += 1;
    }
    while j < m {
        out.push(DiffLine { kind: DiffKind::Added, text: b[j].to_string() });
        j += 1;
    }
    out
}

pub fn changed_count(lines: &[DiffLine]) -> usize {
    lines.iter().filter(|l| l.kind != DiffKind::Same).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_documents_have_no_changes() {
        let lines = diff_lines("a\nb\nc", "a\nb\nc");
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| l.kind == DiffKind::Same));
        assert_eq!(changed_count(&lines), 0);
    }

    #[test]
    fn detects_insert_delete_and_replace() {
        let lines = diff_lines("a\nb\nc", "a\nB\nc\nd");
        assert!(lines.contains(&DiffLine { kind: DiffKind::Removed, text: "b".into() }));
        assert!(lines.contains(&DiffLine { kind: DiffKind::Added, text: "B".into() }));
        assert!(lines.contains(&DiffLine { kind: DiffKind::Added, text: "d".into() }));
        assert!(lines.contains(&DiffLine { kind: DiffKind::Same, text: "a".into() }));
        assert!(lines.contains(&DiffLine { kind: DiffKind::Same, text: "c".into() }));
        assert_eq!(changed_count(&lines), 3);
    }

    #[test]
    fn handles_empty_sides() {
        let add = diff_lines("", "x\ny");
        assert_eq!(changed_count(&add), 2);
        assert!(add.iter().all(|l| l.kind == DiffKind::Added));
        let remove = diff_lines("x", "");
        assert_eq!(remove.len(), 1);
        assert_eq!(remove[0].kind, DiffKind::Removed);
    }
}
