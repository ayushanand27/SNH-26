#![no_main]

use std::path::Path;
use std::sync::OnceLock;

use kisanroute_core::dose::DoseGate;
use libfuzzer_sys::fuzz_target;

static GATE: OnceLock<DoseGate> = OnceLock::new();

fuzz_target!(|data: &[u8]| {
    let gate = GATE.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        DoseGate::load_with_banned(
            &data.join("dose_table.csv"),
            &data.join("aliases.csv"),
            &data.join("banned.csv"),
        )
        .unwrap_or_else(|error| panic!("loading committed dose data: {error}"))
    });
    let text = String::from_utf8_lossy(data);
    let _ = gate.check(&text, None, "Call 1800-180-1551.");
});
