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
/// File stem of the fresh held-out test split.
pub const TEST_V3_NAME: &str = "test_v3";
/// File stem of the replication held-out test split.
pub const TEST_V4_NAME: &str = "test_v4";
/// File stem of the fresh part of the v5 evaluation set (only 11 fresh rows per route remained for the v5 builder after v1 to v4; `scripts/make_test_v5.py` adds the unused dev_v2 rows. That count does not hold for the partial v6 split: on 8 Dec 2026 the full local BhashaBench-Krishi pool left 8,922 fresh Easy and 839 fresh Moderate rows after all nine committed splits).
pub const TEST_V5_NAME: &str = "test_v5_fresh";
/// Default test MCQs per route in v2 (3 routes → 180).
pub const TEST_V2_PER_ROUTE: usize = 60;
/// Default dev MCQs per route in v2 (3 routes → 240).
pub const DEV_V2_PER_ROUTE: usize = 80;
/// Fixed seed for the pre-registered test_v3 sample.
pub const TEST_V3_SEED: u64 = 20261204;
/// Target count per route for the pre-registered test_v3 sample.
pub const TEST_V3_PER_ROUTE: usize = 67;
/// Fixed seed for the pre-registered test_v4 sample.
pub const TEST_V4_SEED: u64 = 20261205;
/// Target count per route for the pre-registered test_v4 sample.
pub const TEST_V4_PER_ROUTE: usize = 67;
/// Fixed seed for the pre-registered test_v5 sample.
pub const TEST_V5_SEED: u64 = 20261206;
/// Target count per route for the pre-registered test_v5 sample.
pub const TEST_V5_PER_ROUTE: usize = 67;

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

/// Build `test_v3` from MCQs not present by id or normalized question text in
/// any v1/v2 split. It uses equal route strata and a fixed, recorded seed.
///
/// # Errors
/// Fails if a frozen split/hash is missing or changed, raw inputs are missing,
/// or there are no eligible MCQs in any route.
pub fn make_split_v3(raw_dir: &Path, splits_dir: &Path, seed: u64) -> anyhow::Result<()> {
    make_fresh_test_split(
        raw_dir,
        splits_dir,
        TEST_V3_NAME,
        &[TEST_NAME, DEV_NAME, TEST_V2_NAME, DEV_V2_NAME],
        TEST_V3_PER_ROUTE,
        seed,
    )
}

/// Build `test_v4` from MCQs absent by id and normalized question text from
/// every v1/v2/v3 split.
///
/// # Errors
/// Fails if a frozen split/hash is missing or changed, raw inputs are missing,
/// or there are no eligible MCQs in every route.
pub fn make_split_v4(raw_dir: &Path, splits_dir: &Path) -> anyhow::Result<()> {
    make_fresh_test_split(
        raw_dir,
        splits_dir,
        TEST_V4_NAME,
        &[TEST_NAME, DEV_NAME, TEST_V2_NAME, DEV_V2_NAME, TEST_V3_NAME],
        TEST_V4_PER_ROUTE,
        TEST_V4_SEED,
    )
}

/// Freeze the pre-registered test_v5 sample: fresh BBK MCQs, disjoint by id and
/// normalised text from every earlier dev and test split, test_v4 included.
///
/// # Errors
/// Fails if a frozen split/hash is missing or changed, raw inputs are missing,
/// or there are no eligible MCQs in every route.
pub fn make_split_v5(raw_dir: &Path, splits_dir: &Path) -> anyhow::Result<()> {
    make_fresh_test_split(
        raw_dir,
        splits_dir,
        TEST_V5_NAME,
        &[
            TEST_NAME,
            DEV_NAME,
            TEST_V2_NAME,
            DEV_V2_NAME,
            TEST_V3_NAME,
            TEST_V4_NAME,
        ],
        TEST_V5_PER_ROUTE,
        TEST_V5_SEED,
    )
}

/// Fixed seed for the partial held-out sample (D52).
pub const TEST_V6_PARTIAL_SEED: u64 = 20261208;
/// Rows wanted per route (Easy and Moderate only) in `test_v6_partial`.
pub const TEST_V6_PARTIAL_PER_ROUTE: usize = 100;

/// Freeze `test_v6_partial`: fresh BBK MCQs (not in any committed split under
/// `splits_dir`, by id and by normalised text), routed by the estimator, 100 Easy
/// and 100 Moderate drawn by `sha256(seed|route|source|id)`. High risk is left
/// out: it has no fresh rows.
///
/// # Errors
/// Fails, writing nothing, if either route has fewer than 100 fresh rows, or
/// if raw inputs are missing.
pub fn make_split_v6_partial(raw_dir: &Path, splits_dir: &Path) -> anyhow::Result<()> {
    let rows = candidates(raw_dir)?;
    let mut ids = std::collections::HashSet::new();
    let mut texts = std::collections::HashSet::new();
    let mut used = Vec::new();
    for entry in std::fs::read_dir(splits_dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let old: Vec<SplitRow> = read_jsonl(&path)?;
        for row in old {
            ids.insert(row.id);
            texts.insert(text_key(&row.question));
        }
        used.push(
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string(),
        );
    }
    used.sort();
    let mut seen_ids = std::collections::HashSet::new();
    let mut seen_texts = std::collections::HashSet::new();
    let mut eligible = Vec::new();
    for row in rows.into_iter().filter(|r| r.source == "bbk") {
        let key = text_key(&row.question);
        if ids.contains(&row.id)
            || texts.contains(&key)
            || !seen_ids.insert(row.id.clone())
            || !seen_texts.insert(key)
        {
            continue;
        }
        eligible.push(row);
    }
    let count = |route: &str| {
        eligible
            .iter()
            .filter(|r| r.route.as_str() == route)
            .count()
    };
    println!(
        "fresh rows after leaving out {} committed splits: easy {}, moderate {}, high_risk {} (not used)",
        used.len(),
        count("easy"),
        count("moderate"),
        count("high_risk")
    );
    for route in ["easy", "moderate"] {
        if count(route) < TEST_V6_PARTIAL_PER_ROUTE {
            bail!(
                "only {} fresh {route} rows, need {TEST_V6_PARTIAL_PER_ROUTE}: nothing written",
                count(route)
            );
        }
    }
    let mut picked = Vec::new();
    for route in ["easy", "moderate"] {
        let mut pool: Vec<&SplitRow> = eligible
            .iter()
            .filter(|r| r.route.as_str() == route)
            .collect();
        let key = |r: &SplitRow| {
            use sha2::{Digest, Sha256};
            hex::encode(Sha256::digest(
                format!("{TEST_V6_PARTIAL_SEED}|{route}|{}|{}", r.source, r.id).as_bytes(),
            ))
        };
        pool.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.id.cmp(&b.id)));
        picked.extend(pool.into_iter().take(TEST_V6_PARTIAL_PER_ROUTE).cloned());
    }
    let hash = freeze(splits_dir, "test_v6_partial", &picked, false)?;
    let meta = serde_json::json!({
        "seed": TEST_V6_PARTIAL_SEED,
        "sampling": "sha256(seed|route|source|id), ascending, tie by id",
        "routes": ["easy", "moderate"],
        "per_route": TEST_V6_PARTIAL_PER_ROUTE,
        "n": picked.len(),
        "high_risk": "no fresh rows; not part of this split",
        "excluded_splits": used,
        "test_v6_partial_sha256": hash,
    });
    std::fs::write(
        splits_dir.join("test_v6_partial.json"),
        format!("{}\n", serde_json::to_string_pretty(&meta)?),
    )?;
    println!("{}", route_counts(&picked));
    println!("test_v6_partial.jsonl sha256 {hash}");
    Ok(())
}

/// Fresh Easy rows wanted in `test_v6_easy` (D59).
pub const TEST_V6_EASY_N: usize = 300;
/// Seed of `test_v6_easy` (D59); differs from `TEST_V6_PARTIAL_SEED`.
pub const TEST_V6_EASY_SEED: u64 = 20261209;

/// Freeze `test_v6_easy` (D59): 300 fresh BBK MCQs the current estimator routes
/// Easy, not in any committed or local split under `splits_dir` (by id and
/// normalised text) and not in `test_v6_partial.ids.txt`. Needs the local
/// `test_v6_partial.jsonl` too, so the text check covers it.
///
/// # Errors
/// Fails, writing nothing, if fewer than 300 fresh Easy rows exist, if the
/// local `test_v6_partial.jsonl` or its ids file is missing, or if raw inputs are missing.
pub fn make_split_v6_easy(raw_dir: &Path, splits_dir: &Path) -> anyhow::Result<()> {
    let rows = candidates(raw_dir)?;
    for f in ["test_v6_partial.jsonl", "test_v6_partial.ids.txt"] {
        if !splits_dir.join(f).exists() {
            bail!("{f} missing in {}: nothing written", splits_dir.display());
        }
    }
    let mut ids = std::collections::HashSet::new();
    let mut texts = std::collections::HashSet::new();
    let mut used = Vec::new();
    for entry in std::fs::read_dir(splits_dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        for row in read_jsonl::<SplitRow>(&path)? {
            ids.insert(row.id);
            texts.insert(text_key(&row.question));
        }
        used.push(
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string(),
        );
    }
    for line in std::fs::read_to_string(splits_dir.join("test_v6_partial.ids.txt"))?.lines() {
        if !line.starts_with('#') && !line.trim().is_empty() {
            ids.insert(line.trim().to_string());
        }
    }
    used.sort();
    let mut seen_ids = std::collections::HashSet::new();
    let mut seen_texts = std::collections::HashSet::new();
    let mut pool = Vec::new();
    for row in rows.into_iter().filter(|r| r.source == "bbk") {
        let key = text_key(&row.question);
        if ids.contains(&row.id)
            || texts.contains(&key)
            || !seen_ids.insert(row.id.clone())
            || !seen_texts.insert(key)
        {
            continue;
        }
        if row.route.as_str() == "easy" {
            pool.push(row);
        }
    }
    println!(
        "fresh Easy rows after leaving out {} splits: {}",
        used.len(),
        pool.len()
    );
    if pool.len() < TEST_V6_EASY_N {
        bail!(
            "only {} fresh Easy rows, need {TEST_V6_EASY_N}: nothing written",
            pool.len()
        );
    }
    let key = |r: &SplitRow| {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(
            format!("{TEST_V6_EASY_SEED}|easy|{}|{}", r.source, r.id).as_bytes(),
        ))
    };
    pool.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.id.cmp(&b.id)));
    let picked: Vec<SplitRow> = pool.into_iter().take(TEST_V6_EASY_N).collect();
    let hash = freeze(splits_dir, "test_v6_easy", &picked, false)?;
    let meta = serde_json::json!({
        "seed": TEST_V6_EASY_SEED,
        "sampling": "sha256(seed|easy|source|id), ascending, tie by id",
        "n": picked.len(),
        "excluded_splits": used,
        "test_v6_easy_sha256": hash,
    });
    std::fs::write(
        splits_dir.join("test_v6_easy.json"),
        format!("{}\n", serde_json::to_string_pretty(&meta)?),
    )?;
    let idlines: Vec<String> = picked.iter().map(|r| r.id.clone()).collect();
    std::fs::write(
        splits_dir.join("test_v6_easy.ids.txt"),
        format!(
            "# ids only; question text is licensed BhashaBench-Krishi and is not committed.\n# sha256 of the full split file is in test_v6_easy.jsonl.sha256\n{}\n",
            idlines.join("\n")
        ),
    )?;
    println!("{}", route_counts(&picked));
    println!("test_v6_easy.jsonl sha256 {hash}");
    Ok(())
}

fn make_fresh_test_split(
    raw_dir: &Path,
    splits_dir: &Path,
    name: &str,
    excluded_names: &[&str],
    target_per_route: usize,
    seed: u64,
) -> anyhow::Result<()> {
    let rows = candidates(raw_dir)?;
    let mut ids = std::collections::HashSet::new();
    let mut texts = std::collections::HashSet::new();
    let mut source_hashes = std::collections::BTreeMap::new();
    for &source_name in excluded_names {
        let path = splits_dir.join(format!("{source_name}.jsonl"));
        let hash = crate::replay::verify_split(&path)?;
        source_hashes.insert(source_name, hash);
        let old: Vec<SplitRow> = read_jsonl(&path)?;
        for row in old {
            ids.insert(row.id);
            texts.insert(text_key(&row.question));
        }
    }

    let mut eligible_ids = std::collections::HashSet::new();
    let mut eligible_texts = std::collections::HashSet::new();
    let mut eligible = Vec::new();
    for row in rows.into_iter().filter(|row| row.source == "bbk") {
        let key = text_key(&row.question);
        if ids.contains(&row.id)
            || texts.contains(&key)
            || !eligible_ids.insert(row.id.clone())
            || !eligible_texts.insert(key)
        {
            continue;
        }
        eligible.push(row);
    }
    let per_route = kisanroute_core::route_split::ROUTES
        .iter()
        .map(|route| eligible.iter().filter(|row| row.route == *route).count())
        .min()
        .unwrap_or(0)
        .min(target_per_route);
    if per_route == 0 {
        bail!("no eligible labelled MCQs remain in every route after exclusions");
    }

    let (split, notes) = route_split_fresh(
        &eligible,
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
        "bbk",
        per_route,
        0,
        seed,
    );
    if !split.dev.is_empty() || split.test.len() != per_route * 3 {
        bail!(
            "{name} selection was not balanced: requested {per_route} per route, got {} rows",
            split.test.len()
        );
    }
    let hash = freeze(splits_dir, name, &split.test, false)?;
    let mut metadata = serde_json::Map::new();
    metadata.insert("seed".into(), serde_json::json!(seed));
    metadata.insert(
        "sampling".into(),
        serde_json::json!("sha256(seed|route|source|id), ascending, tie by id"),
    );
    metadata.insert("source".into(), serde_json::json!("bbk"));
    metadata.insert(
        "target_per_route".into(),
        serde_json::json!(target_per_route),
    );
    metadata.insert("selected_per_route".into(), serde_json::json!(per_route));
    metadata.insert("n".into(), serde_json::json!(split.test.len()));
    metadata.insert(
        "source_split_sha256".into(),
        serde_json::json!(source_hashes),
    );
    metadata.insert(format!("{name}_sha256"), serde_json::json!(hash));
    metadata.insert(
        "excluded_normalized_question_text_from".into(),
        serde_json::json!(excluded_names),
    );
    let metadata_path = splits_dir.join(format!("{name}.json"));
    let serialized = format!("{}\n", serde_json::to_string_pretty(&metadata)?);
    if metadata_path.exists() {
        let existing = std::fs::read_to_string(&metadata_path)
            .with_context(|| format!("reading {}", metadata_path.display()))?;
        if existing != serialized {
            bail!(
                "{} is frozen and its metadata would change",
                metadata_path.display()
            );
        }
    } else {
        std::fs::write(&metadata_path, serialized)
            .with_context(|| format!("writing {}", metadata_path.display()))?;
    }
    for note in notes {
        println!("note: {note}");
    }
    println!("seed {seed}");
    println!("{}", route_counts(&split.test));
    println!("{name}.jsonl sha256 {hash}");
    Ok(())
}

#[cfg(test)]
#[path = "split_tests.rs"]
mod tests;
