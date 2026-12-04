#![no_main]

#[path = "../../crates/app/src/request_id.rs"]
mod request_id;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = request_id::request_id_header(data);
});
