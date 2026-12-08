//! Test-only fixtures built from the shipped data files.

use std::path::{Path, PathBuf};

/// Rows the owner verified on 8 Dec 2026. Tests of the fail-closed path mark
/// them `checked=no` again in a temporary copy, so the property "an unchecked
/// row can never pass" keeps a real-table test now that every shipped row is
/// checked.
const LATE_ROWS: [&str; 3] = [
    "lambda-cyhalothrin,5% EC,cotton,",
    "spinosad,45% SC,cotton,",
    "chlorpyrifos,20% EC,rice,",
];

/// The repository's `data/` folder.
pub(crate) fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// Write a copy of the shipped dose table into `dir` with the 8 Dec rows set
/// to `checked=no`, and return its path. Panics if those rows are gone.
pub(crate) fn table_with_late_rows_unchecked(dir: &Path) -> PathBuf {
    let src = std::fs::read_to_string(data_dir().join("dose_table.csv")).unwrap();
    let mut flipped = 0;
    let out: Vec<String> = src
        .lines()
        .map(|l| {
            if LATE_ROWS.iter().any(|p| l.starts_with(p)) && l.ends_with(",yes") {
                flipped += 1;
                format!("{},no", &l[..l.len() - ",yes".len()])
            } else {
                l.to_string()
            }
        })
        .collect();
    assert_eq!(flipped, 4, "expected the four rows verified on 8 Dec 2026");
    let path = dir.join("dose_table.csv");
    std::fs::write(&path, out.join("\n") + "\n").unwrap();
    path
}
