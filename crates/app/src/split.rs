//! `make-split`: build and freeze the route-stratified `test_v1` / `dev_v1`
//! splits from the raw BhashaBench-Krishi and KCC downloads.
//!
//! See [`kisanroute_core::route_split`] for how rows are picked. Each split is
//! written as JSON Lines with a `.sha256` file beside it (`sha256sum` format),
//! so anyone can check the frozen test set never changed.

use std::path::Path;

use anyhow::{Context, bail};
use kisanroute_core::data::{
    Mcq, McqFields, clean_kcc_rows, normalise_mcq, read_jsonl, sha256_file, write_jsonl,
};
use kisanroute_core::route_split::{
    SplitRow, from_kcc, from_mcq, route_counts, route_split, route_split_fresh, text_key,
};

/// File stem of the frozen test split.
pub const TEST_NAME: &str = "test_v1";
/// File stem of the dev split.
pub const DEV_NAME: &str = "dev_v1";
/// File stem of the fresh test split (see [`make_split_v2`]).
pub const TEST_V2_NAME: &str = "test_v2";
/// File stem of the fresh dev split.
pub const DEV_V2_NAME: &str = "dev_v2";
/// Default test MCQs per route in v2 (3 routes → 180).
pub const TEST_V2_PER_ROUTE: usize = 60;
/// Default dev MCQs per route in v2 (3 routes → 240).
pub const DEV_V2_PER_ROUTE: usize = 80;

/// Read the raw downloads and turn every usable row into a split candidate.
///
/// # Errors
/// Fails if `bbk_raw.jsonl` or `kcc_raw.jsonl` is missing from `raw_dir`
/// (run `scripts/download.py`) or a line is not valid JSON.
pub fn candidates(raw_dir: &Path) -> anyhow::Result<Vec<SplitRow>> {
    let bbk_path = raw_dir.join("bbk_raw.jsonl");
    let kcc_path = raw_dir.join("kcc_raw.jsonl");
    for p in [&bbk_path, &kcc_path] {
        if !p.exists() {
            bail!(
                "{} not found: run `python scripts/download.py` first",
                p.display()
            );
        }
    }
    let bbk: Vec<serde_json::Value> = read_jsonl(&bbk_path)?;
    let fields = McqFields::default();
    let mcqs: Vec<Mcq> = bbk
        .iter()
        .filter_map(|v| normalise_mcq(v, &fields))
        .collect();
    let kcc_raw: Vec<serde_json::Value> = read_jsonl(&kcc_path)?;
    let kcc = clean_kcc_rows(&kcc_raw);
    println!(
        "bbk: {} raw, {} clean MCQs; kcc: {} raw, {} clean rows",
        bbk.len(),
        mcqs.len(),
        kcc_raw.len(),
        kcc.len()
    );
    Ok(mcqs
        .iter()
        .map(from_mcq)
        .chain(kcc.iter().map(from_kcc))
        .collect())
}

/// Write `rows` to `{dir}/{name}.jsonl` and its hash to `{dir}/{name}.jsonl.sha256`.
///
/// A split that already exists with different contents is never overwritten
/// unless `force` is set, because the test set must stay frozen.
///
/// # Errors
/// Fails if a file cannot be read or written, or the split would change
/// without `force`.
pub fn freeze(dir: &Path, name: &str, rows: &[SplitRow], force: bool) -> anyhow::Result<String> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let file = format!("{name}.jsonl");
    let path = dir.join(&file);
    let tmp = dir.join(format!("{file}.new"));
    write_jsonl(&tmp, rows)?;
    let new_hash = sha256_file(&tmp)?;
    if path.exists() && !force {
        let old_hash = sha256_file(&path)?;
        if old_hash != new_hash {
            std::fs::remove_file(&tmp).ok();
            bail!(
                "{} is frozen (sha256 {old_hash}) and this run would change it (sha256 {new_hash}); pass --force only if you mean to replace it",
                path.display()
            );
        }
    }
    std::fs::rename(&tmp, &path).with_context(|| format!("writing {}", path.display()))?;
    let sha_path = dir.join(format!("{file}.sha256"));
    std::fs::write(&sha_path, format!("{new_hash}  {file}\n"))
        .with_context(|| format!("writing {}", sha_path.display()))?;
    Ok(new_hash)
}

/// Build both splits from `raw_dir`, freeze them in `splits_dir`, and print
/// route counts and hashes.
///
/// # Errors
/// As [`candidates`], [`route_split`] (a route/source cell too small) and [`freeze`].
pub fn make_split(
    raw_dir: &Path,
    splits_dir: &Path,
    test: usize,
    dev: usize,
    seed: u64,
    force: bool,
) -> anyhow::Result<()> {
    let rows = candidates(raw_dir)?;
    let split = route_split(&rows, test, dev, seed)?;
    let test_hash = freeze(splits_dir, TEST_NAME, &split.test, force)?;
    let dev_hash = freeze(splits_dir, DEV_NAME, &split.dev, force)?;
    println!("seed {seed}");
    println!("{TEST_NAME}:\n{}", route_counts(&split.test));
    println!("{DEV_NAME}:\n{}", route_counts(&split.dev));
    println!("{TEST_NAME}.jsonl sha256 {test_hash}");
    println!("{DEV_NAME}.jsonl sha256 {dev_hash}");
    Ok(())
}

/// Build and freeze `test_v2` / `dev_v2`: MCQ-only (`bbk`), with every id
/// and question text of `test_v1` / `dev_v1` left out. See
/// [`route_split_fresh`] for the rule.
///
/// Why v2: test_v1 was scored once and then studied to find why the router
/// lost, so any change made after that must be judged on questions nobody
/// has looked at. MCQ-only because only MCQs have a gold letter.
///
/// # Errors
/// As [`candidates`] and [`freeze`]; also fails if a v1 split is missing
/// (it must be excluded) or a v2 split would come out empty.
pub fn make_split_v2(
    raw_dir: &Path,
    splits_dir: &Path,
    test_per_route: usize,
    dev_per_route: usize,
    seed: u64,
    force: bool,
) -> anyhow::Result<()> {
    let rows = candidates(raw_dir)?;
    let mut ids = std::collections::HashSet::new();
    let mut texts = std::collections::HashSet::new();
    for name in [TEST_NAME, DEV_NAME] {
        let p = splits_dir.join(format!("{name}.jsonl"));
        if !p.exists() {
            bail!("{} not found: v2 must leave out every v1 row", p.display());
        }
        let old: Vec<SplitRow> = read_jsonl(&p)?;
        for r in old {
            texts.insert(text_key(&r.question));
            ids.insert(r.id);
        }
    }
    let (split, notes) = route_split_fresh(
        &rows,
        &ids,
        &texts,
        "bbk",
        test_per_route,
        dev_per_route,
        seed,
    );
    if split.test.is_empty() || split.dev.is_empty() {
        bail!("no MCQs left for v2 after leaving out v1");
    }
    for n in &notes {
        println!("note: {n}");
    }
    let test_hash = freeze(splits_dir, TEST_V2_NAME, &split.test, force)?;
    let dev_hash = freeze(splits_dir, DEV_V2_NAME, &split.dev, force)?;
    println!("seed {seed}; left out {} v1 ids", ids.len());
    println!("{TEST_V2_NAME}:\n{}", route_counts(&split.test));
    println!("{DEV_V2_NAME}:\n{}", route_counts(&split.dev));
    println!("{TEST_V2_NAME}.jsonl sha256 {test_hash}");
    println!("{DEV_V2_NAME}.jsonl sha256 {dev_hash}");
    Ok(())
}

#[cfg(test)]
#[path = "split_tests.rs"]
mod tests;
