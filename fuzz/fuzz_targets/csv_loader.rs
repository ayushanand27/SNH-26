#![no_main]

use kisanroute_core::dose::DoseGate;
use kisanroute_core::normalize::parse_aliases;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = parse_aliases(&text);

    let directory = std::env::temp_dir().join(format!(
        "kisanroute-fuzz-csv-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).expect("create fuzz temp directory");
    let table = directory.join("dose_table.csv");
    let aliases = directory.join("aliases.csv");
    let banned = directory.join("banned.csv");
    std::fs::write(&table, data).expect("write dose table input");
    std::fs::write(&aliases, data).expect("write aliases input");
    std::fs::write(
        &banned,
        b"chemical,crops,why\nendosulfan,,banned\n",
    )
    .expect("write banned fixture");
    let _ = DoseGate::load_with_banned(&table, &aliases, &banned);
});
